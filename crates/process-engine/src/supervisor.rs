//! Async child process spawning, stdout/stderr log streaming, and crash recovery supervision.

use std::process::Stdio;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot};
use tracing::{debug, warn};
use vorqex_core::{EventBus, PlatformEvent};

use crate::error::{ProcessError, Result};
use crate::logs::{LogRingBuffer, LogStream};
use crate::spec::ProcessSpec;
use crate::state::{ProcessInfo, ProcessState, now_ms, probe_pid_rss_kb};

/// Control commands sent from [`crate::ProcessEngine`] to a running supervisor task.
pub enum SupervisorCommand {
    /// Stop the process gracefully and terminate the supervisor loop.
    Stop(oneshot::Sender<()>),
    /// Restart the process immediately and report result.
    Restart(oneshot::Sender<Result<()>>),
}

/// Shared runtime state owned by a single supervised process entry.
pub struct ManagedProcess {
    /// Original immutable process specification.
    pub spec: ProcessSpec,
    /// Bounded stdout/stderr log ring buffer.
    pub logs: LogRingBuffer,
    /// Live runtime state.
    pub state: Arc<RwLock<ProcessState>>,
    /// Total restarts performed.
    pub restart_count: Arc<RwLock<u32>>,
    /// Bounded control channel to the background supervisor task.
    pub cmd_tx: mpsc::Sender<SupervisorCommand>,
}

impl ManagedProcess {
    /// Constructs a live [`ProcessInfo`] snapshot.
    #[must_use]
    pub fn snapshot(&self) -> ProcessInfo {
        let state = self
            .state
            .read()
            .map_or(ProcessState::Starting, |g| g.clone());
        let restart_count = self.restart_count.read().map_or(0, |g| *g);

        let (rss_kb, uptime_ms) = match &state {
            ProcessState::Running { pid, started_at_ms } => (
                probe_pid_rss_kb(*pid),
                Some(now_ms().saturating_sub(*started_at_ms)),
            ),
            _ => (None, None),
        };

        ProcessInfo {
            id: self.spec.id.clone(),
            name: self.spec.name.clone(),
            state,
            restart_count,
            rss_kb,
            uptime_ms,
        }
    }
}

/// Spawns a child process and launches its background supervisor task.
#[allow(clippy::too_many_lines)]
pub fn spawn_supervised(spec: ProcessSpec, events: EventBus) -> Result<ManagedProcess> {
    let logs = LogRingBuffer::new(spec.max_log_lines);
    let initial_child = spawn_child(&spec, &logs)?;
    let initial_pid = initial_child.id().unwrap_or(0);
    let initial_state = ProcessState::Running {
        pid: initial_pid,
        started_at_ms: now_ms(),
    };

    let state = Arc::new(RwLock::new(initial_state.clone()));
    let restart_count = Arc::new(RwLock::new(0_u32));
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<SupervisorCommand>(8);

    emit_state(&events, &spec.id, &initial_state);

    let sup_spec = spec.clone();
    let sup_logs = logs.clone();
    let sup_state = Arc::clone(&state);
    let sup_restarts = Arc::clone(&restart_count);
    let sup_events = events;

    tokio::spawn(async move {
        let mut child_opt: Option<Child> = Some(initial_child);
        let mut attempt: u32 = 0;

        loop {
            let Some(mut child) = child_opt.take() else {
                break;
            };

            tokio::select! {
                cmd = cmd_rx.recv() => {
                    match cmd {
                        Some(SupervisorCommand::Stop(_)) | None => {
                            set_state(&sup_state, &sup_events, &sup_spec.id, ProcessState::Stopping);
                            let exit_code = terminate_child(&mut child).await;
                            set_state(
                                &sup_state,
                                &sup_events,
                                &sup_spec.id,
                                ProcessState::Stopped { exit_code },
                            );
                            if let Some(SupervisorCommand::Stop(tx)) = cmd {
                                let _ = tx.send(());
                            }
                            break;
                        }
                        Some(SupervisorCommand::Restart(ack)) => {
                            set_state(&sup_state, &sup_events, &sup_spec.id, ProcessState::Stopping);
                            let _ = terminate_child(&mut child).await;
                            match spawn_child(&sup_spec, &sup_logs) {
                                Ok(new_child) => {
                                    let pid = new_child.id().unwrap_or(0);
                                    if let Ok(mut rc) = sup_restarts.write() {
                                        *rc += 1;
                                    }
                                    attempt = 0;
                                    set_state(
                                        &sup_state,
                                        &sup_events,
                                        &sup_spec.id,
                                        ProcessState::Running {
                                            pid,
                                            started_at_ms: now_ms(),
                                        },
                                    );
                                    child_opt = Some(new_child);
                                    let _ = ack.send(Ok(()));
                                }
                                Err(err) => {
                                    set_state(
                                        &sup_state,
                                        &sup_events,
                                        &sup_spec.id,
                                        ProcessState::Failed {
                                            exit_code: None,
                                            reason: err.to_string(),
                                        },
                                    );
                                    let _ = ack.send(Err(err));
                                    break;
                                }
                            }
                        }
                    }
                }
                status = child.wait() => {
                    let exit_code = status.ok().and_then(|s| s.code());
                    debug!(process = %sup_spec.id, exit_code = ?exit_code, "supervised process exited");

                    if sup_spec.restart_policy.should_restart(exit_code) {
                        attempt = attempt.saturating_add(1);
                        if let Some(backoff_ms) = sup_spec.restart_policy.backoff_for_attempt(attempt) {
                            set_state(
                                &sup_state,
                                &sup_events,
                                &sup_spec.id,
                                ProcessState::Restarting { attempt, backoff_ms },
                            );

                            // Wait for backoff, remaining responsive to Stop commands
                            let sleep = tokio::time::sleep(Duration::from_millis(backoff_ms));
                            tokio::pin!(sleep);
                            let mut stopped_during_backoff = false;

                            tokio::select! {
                                () = &mut sleep => {}
                                cmd = cmd_rx.recv() => {
                                    if let Some(SupervisorCommand::Stop(ack)) = cmd {
                                        set_state(
                                            &sup_state,
                                            &sup_events,
                                            &sup_spec.id,
                                            ProcessState::Stopped { exit_code },
                                        );
                                        let _ = ack.send(());
                                        stopped_during_backoff = true;
                                    } else if cmd.is_none() {
                                        stopped_during_backoff = true;
                                    }
                                }
                            }

                            if stopped_during_backoff {
                                break;
                            }

                            match spawn_child(&sup_spec, &sup_logs) {
                                Ok(new_child) => {
                                    let pid = new_child.id().unwrap_or(0);
                                    if let Ok(mut rc) = sup_restarts.write() {
                                        *rc += 1;
                                    }
                                    set_state(
                                        &sup_state,
                                        &sup_events,
                                        &sup_spec.id,
                                        ProcessState::Running {
                                            pid,
                                            started_at_ms: now_ms(),
                                        },
                                    );
                                    child_opt = Some(new_child);
                                    continue;
                                }
                                Err(err) => {
                                    warn!(process = %sup_spec.id, error = %err, "restart spawn failed");
                                    set_state(
                                        &sup_state,
                                        &sup_events,
                                        &sup_spec.id,
                                        ProcessState::Failed {
                                            exit_code,
                                            reason: err.to_string(),
                                        },
                                    );
                                    break;
                                }
                            }
                        }

                        set_state(
                            &sup_state,
                            &sup_events,
                            &sup_spec.id,
                            ProcessState::Failed {
                                exit_code,
                                reason: "maximum restart attempts exhausted".to_owned(),
                            },
                        );
                        break;
                    }

                    set_state(
                        &sup_state,
                        &sup_events,
                        &sup_spec.id,
                        ProcessState::Stopped { exit_code },
                    );
                    break;
                }
            }
        }
    });

    Ok(ManagedProcess {
        spec,
        logs,
        state,
        restart_count,
        cmd_tx,
    })
}

fn spawn_child(spec: &ProcessSpec, logs: &LogRingBuffer) -> Result<Child> {
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    if let Some(ref dir) = spec.working_dir {
        cmd.current_dir(dir);
    }

    if !spec.inherit_env {
        cmd.env_clear();
        #[cfg(windows)]
        {
            // Windows processes require SystemRoot/SystemDrive for CRT and Winsock DLL loading.
            for key in ["SystemRoot", "SYSTEMROOT", "SystemDrive", "TEMP", "TMP"] {
                if let Ok(val) = std::env::var(key) {
                    cmd.env(key, val);
                }
            }
        }
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }

    let mut child = cmd.spawn().map_err(|source| ProcessError::SpawnFailed {
        id: spec.id.clone(),
        source,
    })?;

    if let Some(stdout) = child.stdout.take() {
        let buf = logs.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                buf.push(LogStream::Stdout, line);
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let buf = logs.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                buf.push(LogStream::Stderr, line);
            }
        });
    }

    Ok(child)
}

async fn terminate_child(child: &mut Child) -> Option<i32> {
    let _ = child.start_kill();
    child.wait().await.ok().and_then(|s| s.code())
}

fn set_state(
    state_lock: &Arc<RwLock<ProcessState>>,
    events: &EventBus,
    id: &str,
    new_state: ProcessState,
) {
    emit_state(events, id, &new_state);
    if let Ok(mut guard) = state_lock.write() {
        *guard = new_state;
    }
}

fn emit_state(events: &EventBus, id: &str, state: &ProcessState) {
    let payload = serde_json::json!({
        "process_id": id,
        "state": state,
    })
    .to_string();
    events.publish(
        "process-engine",
        PlatformEvent::Custom {
            topic: "process.state".to_owned(),
            payload,
        },
    );
}
