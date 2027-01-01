# ADR-0011: JVM Ecosystem Runtime Adapter (Java, Kotlin, Scala, Groovy, Clojure)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 10 — JVM Runtime (Milestone 2: Universal Runtime)

## Context

VORQEX must support the JVM ecosystem (Java, Kotlin, Scala, Groovy, Clojure) across Maven, Gradle, sbt, Leiningen/deps.edn, and standalone JAR artifacts while respecting low-RAM hardware constraints.

## Decisions

1. **Unified `vorqex_runtime::jvm` Module**:
   - Detects all 5 JVM languages and build manifests (`pom.xml`, `build.gradle`, `build.gradle.kts`, `build.sbt`, `deps.edn`, `project.clj`, and standalone `*.jar` files) without external parsing dependencies.
   - Probes `java -version` lazily (using stderr fallback in `probe_version`).

2. **Resource-Conscious Default JVM Flags**:
   - Injects `-XX:+UseContainerSupport` and `-XX:MaxRAMPercentage=75.0` by default on `java` launches so JVM heap sizing adapts gracefully to cgroups/memory-constrained nodes.

3. **Zero-Fragmentation Registration**:
   - Registered inside `vorqex_runtime::register_ecosystem_adapters(&RuntimeRegistry)` alongside `.NET`.

## Consequences

- Zero new external crate dependencies added.
- `xrun runtime list` and `RuntimeManager` now support `"auto"` detection for Java, Kotlin, Scala, Groovy, and Clojure projects.
