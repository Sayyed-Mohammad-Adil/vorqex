// VORQEX XScript Deployment Example (Master Spec Section 8)

project "my-application" {
    runtime: "auto"
    instances: 3

    resources {
        cpu: "2"
        memory: "2GB"
    }

    restart: true

    health_check {
        enabled: true
    }

    scaling {
        min: 2
        max: 10
        cpu: 75
    }
}

on crash {
    recover()
}

on deployment_failed {
    rollback()
}

deploy()
