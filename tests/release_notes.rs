//! `packaging/release-notes.sh` writes the description of a GitHub release.

#[test]
fn release_job_fills_the_description() {
    let workflow = include_str!("../.github/workflows/release.yml");
    for needle in [
        "fetch-depth: 0",
        r#"bash packaging/release-notes.sh "$GITHUB_REF_NAME" > notes.md"#,
        "--notes-file notes.md",
    ] {
        assert!(workflow.contains(needle), "release.yml is missing {needle}");
    }
}

#[cfg(unix)]
mod script {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    struct Repo(PathBuf);

    impl Repo {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("release-notes-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let repo = Repo(dir);
            repo.git(&["init", "-q"]);
            repo
        }

        fn run(&self, program: &str, args: &[&str]) -> String {
            let output = Command::new(program)
                .args(args)
                .current_dir(&self.0)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_AUTHOR_NAME", "test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{program} {args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        }

        fn git(&self, args: &[&str]) {
            self.run("git", args);
        }

        fn commit(&self, subject: &str) {
            self.git(&["commit", "-q", "--allow-empty", "-m", subject]);
        }

        fn notes(&self, tag: &str) -> String {
            let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/release-notes.sh");
            self.run("bash", &[script.to_str().unwrap(), tag])
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The changelog as `heading` and `subject` lines, without commit hashes.
    fn changelog(notes: &str) -> Vec<&str> {
        notes
            .split_once("## Changelog\n")
            .expect("the notes must have a changelog")
            .1
            .lines()
            .map(|line| match line.strip_prefix("* ") {
                Some(entry) => entry.split_once(' ').unwrap().1,
                None => line,
            })
            .collect()
    }

    #[test]
    fn groups_the_commits_since_the_previous_tag() {
        let repo = Repo::new("groups");
        repo.commit("✨ feat: released before");
        repo.git(&["tag", "v0.1.0"]);
        for subject in [
            "📚 docs(readme): explain",
            "🐛 fix(ui): align",
            "✨ feat(tray): add menu",
            "💥 feat!: drop the old config",
            "🧪 test: cover menu",
            "👷 ci: cache",
            "🔧 chore: bump",
            "🎨 style: format",
            "🔧 build: package",
            "♻️ refactor(core): split",
            "⚡ perf: poll less",
            "✨ feat(tray): add icon",
        ] {
            repo.commit(subject);
        }
        repo.git(&["tag", "-a", "v0.2.0", "-m", "v0.2.0"]);

        assert_eq!(
            changelog(&repo.notes("v0.2.0")),
            [
                "### ⚠️ Breaking changes",
                "💥 feat!: drop the old config",
                "### ✨ Features",
                "✨ feat(tray): add menu",
                "✨ feat(tray): add icon",
                "### 🐛 Bug fixes",
                "🐛 fix(ui): align",
                "### ⚡ Performance",
                "⚡ perf: poll less",
                "### ♻️ Refactoring",
                "♻️ refactor(core): split",
                "### 📚 Documentation",
                "📚 docs(readme): explain",
                "### Other",
                "🔧 build: package",
            ]
        );
    }

    #[test]
    fn first_release_lists_the_whole_history_and_its_assets() {
        let repo = Repo::new("first");
        repo.commit("✨ feat: start");
        repo.git(&["tag", "v0.1.0"]);

        let notes = repo.notes("v0.1.0");
        assert_eq!(changelog(&notes), ["### ✨ Features", "✨ feat: start"]);
        for needle in [
            "werbot-tray_0.1.0_macos_universal.zip",
            "werbot-tray_0.1.0_windows_x64.msi",
            "werbot-tray_0.1.0_linux_amd64.deb",
            "werbot-tray_0.1.0_linux_amd64.AppImage",
            "checksums.txt",
            "https://github.com/werbot/werbot-app/blob/v0.1.0/README.md",
        ] {
            assert!(notes.contains(needle), "the notes are missing {needle}");
        }
    }
}
