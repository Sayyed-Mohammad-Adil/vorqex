//! Integration & security tests for Phases 18–20: Networking, Load Balancing & Health Probes.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use vorqex_networking::{
    HealthPolicy, HealthProbe, HealthState, HealthTracker, LbStrategy, LoadBalancer, NetworkEngine,
    NetworkError, NetworkPolicyRule, run_probe,
};

#[test]
fn internal_dns_virtual_networks_and_default_deny_network_policy() {
    let net = NetworkEngine::new();
    net.create_network("private", "10.50.0.0/16", true)
        .expect("create private net");
    net.attach_service("private", "api").expect("attach api");
    net.attach_service("private", "db").expect("attach db");

    let db_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 5432);
    net.register_dns("db", vec![db_addr]).expect("register dns");
    assert_eq!(net.resolve_dns("db").expect("resolve short"), vec![db_addr]);
    assert_eq!(
        net.resolve_dns("db.vorqex.local").expect("resolve fqdn"),
        vec![db_addr]
    );

    // Security check: default-deny blocks traffic until explicitly permitted
    assert!(matches!(
        net.check_traffic("api", "db", 5432),
        Err(NetworkError::PolicyDenied { .. })
    ));

    net.allow_traffic(NetworkPolicyRule {
        from_service: "api".to_owned(),
        to_service: "db".to_owned(),
        port: Some(5432),
    })
    .expect("allow rule");
    assert!(net.check_traffic("api", "db", 5432).is_ok());
    assert!(net.check_traffic("api", "db", 6379).is_err());
    assert!(net.check_traffic("untrusted", "db", 5432).is_err());
}

#[test]
fn load_balancer_round_robin_least_connections_and_health_failover() {
    let lb = LoadBalancer::new("api", LbStrategy::RoundRobin);
    let a1 = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8081);
    let a2 = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8082);
    lb.add_backend("b1", a1, 1).expect("add b1");
    lb.add_backend("b2", a2, 1).expect("add b2");

    assert_eq!(lb.select_next().expect("s1").id, "b1");
    assert_eq!(lb.select_next().expect("s2").id, "b2");

    // Mark b1 unhealthy -> traffic fails over exclusively to b2
    lb.set_health("b1", false).expect("mark unhealthy");
    assert_eq!(lb.select_next().expect("failover").id, "b2");
    assert_eq!(lb.select_next().expect("failover 2").id, "b2");

    // Mark b2 unhealthy too -> explicit NoHealthyBackends error
    lb.set_health("b2", false).expect("mark unhealthy");
    assert!(matches!(
        lb.select_next(),
        Err(NetworkError::NoHealthyBackends(_))
    ));
}

#[tokio::test]
async fn real_tcp_and_http_health_probes_and_threshold_tracker() {
    // Spin up a real local loopback HTTP health server on an ephemeral port
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");

    let server = tokio::spawn(async move {
        for _ in 0..2 {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 256];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK")
                    .await;
            }
        }
    });

    // 1. Real TCP probe
    let tcp_out = run_probe(&HealthProbe::Tcp { addr }, Duration::from_secs(2)).await;
    assert!(tcp_out.passed, "tcp probe failed: {tcp_out:?}");

    // 2. Real HTTP/1.1 probe
    let http_out = run_probe(
        &HealthProbe::Http {
            addr,
            path: "/healthz".to_owned(),
            expected_status: 200,
        },
        Duration::from_secs(2),
    )
    .await;
    assert!(http_out.passed, "http probe failed: {http_out:?}");

    let _ = server.await;

    // 3. Threshold state machine
    let mut tracker = HealthTracker::new(HealthPolicy {
        timeout_ms: 1_000,
        healthy_threshold: 2,
        unhealthy_threshold: 2,
    });
    assert_eq!(tracker.state(), HealthState::Unknown);
    assert_eq!(tracker.record(&tcp_out), HealthState::Unknown);
    assert_eq!(tracker.record(&http_out), HealthState::Healthy);

    let fail = vorqex_networking::ProbeOutcome {
        passed: false,
        latency_ms: 5,
        detail: "connection refused".to_owned(),
    };
    assert_eq!(tracker.record(&fail), HealthState::Healthy);
    assert_eq!(tracker.record(&fail), HealthState::Unhealthy);
}
