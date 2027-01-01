//! Integration tests for Phase 10: JVM Runtime Adapter (Java, Kotlin, Scala, Groovy, Clojure).

use std::fs;
use std::path::PathBuf;

use vorqex_runtime::{
    JvmBuildTool, JvmLanguage, JvmRuntimeAdapter, inspect_jvm_project, register_ecosystem_adapters,
};
use vorqex_runtime_manager::RuntimeRegistry;

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_jvm_{name}_{}", std::process::id()))
}

#[test]
fn detects_all_five_jvm_languages_and_builds_jar_launch_plans() {
    // 1. Java (Maven)
    let java_dir = temp_dir("java");
    let _ = fs::remove_dir_all(&java_dir);
    fs::create_dir_all(&java_dir).expect("mkdir");
    fs::write(java_dir.join("pom.xml"), "<project><artifactId>demo</artifactId></project>")
        .expect("write pom");
    let info = inspect_jvm_project(&java_dir).expect("detect java");
    assert_eq!(info.language, JvmLanguage::Java);
    assert_eq!(info.build_tool, JvmBuildTool::Maven);

    // 2. Kotlin (Gradle KTS)
    let kt_dir = temp_dir("kotlin");
    let _ = fs::remove_dir_all(&kt_dir);
    fs::create_dir_all(&kt_dir).expect("mkdir");
    fs::write(kt_dir.join("build.gradle.kts"), "plugins { kotlin(\"jvm\") }").expect("write kts");
    let kt_info = inspect_jvm_project(&kt_dir).expect("detect kotlin");
    assert_eq!(kt_info.language, JvmLanguage::Kotlin);
    assert_eq!(kt_info.build_tool, JvmBuildTool::Gradle);

    // 3. Scala (sbt)
    let scala_dir = temp_dir("scala");
    let _ = fs::remove_dir_all(&scala_dir);
    fs::create_dir_all(&scala_dir).expect("mkdir");
    fs::write(scala_dir.join("build.sbt"), "scalaVersion := \"3.4.0\"").expect("write sbt");
    let scala_info = inspect_jvm_project(&scala_dir).expect("detect scala");
    assert_eq!(scala_info.language, JvmLanguage::Scala);
    assert_eq!(scala_info.build_tool, JvmBuildTool::Sbt);

    // 4. Groovy (Gradle)
    let groovy_dir = temp_dir("groovy");
    let _ = fs::remove_dir_all(&groovy_dir);
    fs::create_dir_all(&groovy_dir).expect("mkdir");
    fs::write(groovy_dir.join("build.gradle"), "plugins { id 'groovy' }").expect("write gradle");
    let groovy_info = inspect_jvm_project(&groovy_dir).expect("detect groovy");
    assert_eq!(groovy_info.language, JvmLanguage::Groovy);

    // 5. Clojure (deps.edn)
    let clj_dir = temp_dir("clojure");
    let _ = fs::remove_dir_all(&clj_dir);
    fs::create_dir_all(&clj_dir).expect("mkdir");
    fs::write(clj_dir.join("deps.edn"), "{:paths [\"src\"]}").expect("write deps.edn");
    let clj_info = inspect_jvm_project(&clj_dir).expect("detect clojure");
    assert_eq!(clj_info.language, JvmLanguage::Clojure);
    assert_eq!(clj_info.build_tool, JvmBuildTool::ClojureDeps);

    // 6. Standalone JAR launch plan with memory-aware flags
    let jar_dir = temp_dir("jar");
    let _ = fs::remove_dir_all(&jar_dir);
    fs::create_dir_all(&jar_dir).expect("mkdir");
    fs::write(jar_dir.join("service.jar"), b"PK\x03\x04").expect("write jar");

    let adapter = JvmRuntimeAdapter::new();
    let plan = adapter
        .build_launch_plan("java", &jar_dir, None, &["--port=8080".to_owned()])
        .expect("jar launch plan");
    assert_eq!(plan.program, "java");
    assert!(plan.args.contains(&"-XX:+UseContainerSupport".to_owned()));
    assert!(plan.args.contains(&"-jar".to_owned()));
    assert!(plan.args.iter().any(|a| a.ends_with("service.jar")));

    // 7. Lazy registration & auto-detection via RuntimeRegistry
    let registry = RuntimeRegistry::new();
    register_ecosystem_adapters(&registry);
    let detected = registry
        .detect_project_runtimes(&kt_dir)
        .expect("auto-detect jvm");
    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].id, "jvm");

    for d in [java_dir, kt_dir, scala_dir, groovy_dir, clj_dir, jar_dir] {
        let _ = fs::remove_dir_all(&d);
    }
}
