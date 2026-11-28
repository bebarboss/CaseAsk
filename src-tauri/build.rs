fn main() {
    // Baked-at-build Teams server defaults come from the environment (GitHub Secrets in CI).
    // Recompile when they change so a secret-only change still takes effect.
    println!("cargo:rerun-if-env-changed=CASEASK_TEAMS_SERVER_URL");
    println!("cargo:rerun-if-env-changed=CASEASK_TEAMS_TOKEN");
    tauri_build::build()
}
