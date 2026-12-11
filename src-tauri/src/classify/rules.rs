//! Path rules: git-pkgs/roles' corpus (roles.json, matched with the semantics of its roles.go), git-pkgs/manifests'
//! manifest, lockfile and registry-config names, and the fork's own additions. Roles are additive, as in
//! git-pkgs; `classify_path` then picks one class by the precedence in `PRECEDENCE`. See NOTICE.

use std::sync::OnceLock;

use serde::Deserialize;

use super::Class;

/// A convention a path can match. The first 18 are git-pkgs/roles'; the rest are the fork's.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
enum Role {
    Source,
    Test,
    Fixture,
    Example,
    Benchmark,
    Fuzz,
    Vendor,
    Generated,
    BuildOutput,
    Cache,
    Documentation,
    Legal,
    Build,
    Ci,
    Packaging,
    Tooling,
    Configuration,
    Minified,
    /// A package manager's resolved versions (git-pkgs/manifests `Lockfile`/`Supplement`, or a roles rule with
    /// subtype `lockfile`).
    Lockfile,
    /// A dependency manifest (git-pkgs/manifests `Manifest`).
    Manifest,
    /// Package-manager settings that can redirect where packages come from (`.npmrc`, `pip.conf`…). Never skimmed.
    RegistryConfig,
    Migration,
    /// A prose file by extension (`.md`, `.rst`…).
    Prose,
}

/// Role → class, first match wins. Follows git-pkgs/review `category`, with lockfiles and registry configs split
/// out, and test ahead of dependency manifests.
const PRECEDENCE: &[(&[Role], Class)] = &[
    (&[Role::RegistryConfig], Class::Config),
    (&[Role::Lockfile], Class::Lockfile),
    (&[Role::Vendor], Class::Vendored),
    (&[Role::Generated, Role::BuildOutput, Role::Minified, Role::Cache], Class::Generated),
    (&[Role::Migration], Class::Migration),
    (&[Role::Ci], Class::Ci),
    (&[Role::Test, Role::Fixture, Role::Benchmark, Role::Fuzz], Class::Test),
    (&[Role::Manifest], Class::Manifest),
    (&[Role::Prose], Class::Docs),
    (&[Role::Source, Role::Example], Class::Source),
    (&[Role::Documentation, Role::Legal], Class::Docs),
    (&[Role::Build, Role::Packaging, Role::Tooling], Class::Build),
    (&[Role::Configuration], Class::Config),
];

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    /// A directory component equal to the pattern.
    Directory,
    /// A directory component equal to the pattern, ignoring case.
    DirectoryFold,
    /// A directory whose path is, or ends with `/` + , the pattern.
    DirectoryPath,
    /// A file name equal to the pattern.
    Filename,
    /// A file name whose part before the first `.` equals the pattern (ignoring case) and whose rest is one of
    /// `extensions`.
    StemFold,
    /// A file name starting with the pattern (ignoring case), followed by its end or `.`, `-`, `_` (unless the
    /// pattern ends with `_`), and with its last extension in `extensions` when given.
    PrefixFold,
    Suffix,
    SuffixFold,
    /// A file name starting with the pattern (case-sensitive), as git-pkgs/manifests `PrefixMatch`.
    Prefix,
    /// A file name containing the pattern (case-sensitive), as upstream Diffity's `.generated.` check.
    Contains,
}

#[derive(Deserialize, Debug)]
struct Rule {
    id: String,
    kind: Kind,
    pattern: String,
    role: Role,
    #[serde(default)]
    subtype: Option<String>,
    #[serde(default)]
    extensions: Vec<String>,
    /// Where the rule comes from in the fork: `roles`, `manifests` or `fork` (the corpus' own `source` field, its
    /// upstream provenance, is ignored).
    #[serde(skip_deserializing, default = "roles_source")]
    source: String,
}

fn roles_source() -> String {
    "roles".into()
}

/// Rules from roles.json the fork leaves out: `features/` is a cucumber convention in Ruby but an ordinary source
/// folder in front ends (this repo's `src/features/`).
const DROPPED_ROLES_RULES: &[&str] = &["test.directory.features"];

/// git-pkgs/manifests names, as (role, kind, patterns). Left out on purpose: names too broad to trust by path
/// (`metadata.json`, `sources.json`, `*.spec`, ivy `*-test.xml`), and container/CI/VCS files that are not dependency
/// manifests to a reviewer (Dockerfile, compose files, workflows, `.gitmodules`, `.pre-commit-config.yaml`,
/// Vagrantfile, PKGBUILD, APKBUILD), which other rules place.
const MANIFESTS: &[(Role, Kind, &[&str])] = &[
    (Role::Manifest, Kind::Filename, &[
        "apm.yml", ".tool-versions", "MODULE.bazel", "Brewfile", "buf.yaml", "Cargo.toml", "Cartfile", "Cartfile.private",
        "metadata.rb", "Berksfile", "project.clj", "deps.edn", "bb.edn", "Podfile", "composer.json", "conanfile.txt",
        "conanfile.py", "environment.yml", "environment.yaml", "cpanfile", "Makefile.PL", "Build.PL", "dist.ini",
        "META.json", "META.yml", "DESCRIPTION", "shard.yml", "dub.json", "dub.sdl", "elm.json", "elm-package.json",
        "Gemfile", "gems.rb", "gleam.toml", "go.mod", "glide.yaml", "Gopkg.toml", "Godeps", "manifest.scm",
        "cabal.project", "stack.yaml", "haxelib.json", "Chart.yaml", "requirements.yaml", "mix.exs", "Project.toml",
        "REQUIRE", "lakefile.toml", "lakefile.lean", "build.gradle", "build.gradle.kts", "ivy.xml", "pom.xml",
        "build.sbt", "flake.nix", "bower.json", "deno.json", "deno.jsonc", "package.json", "packages.config",
        "Directory.Packages.props", "project.json", "Project.json", "opam", "pubspec.yaml", "Pipfile", "pyproject.toml",
        "setup.py", "setup.cfg", "requirements.txt", "requirements.frozen", "rebar.config", "Package.swift",
        "vcpkg.json", "pnpm-workspace.yaml",
    ]),
    (Role::Manifest, Kind::Suffix, &[
        ".podspec", ".gemspec", "-manifest.scm", ".cabal", ".p5m", ".rockspec", ".nimble", ".csproj", ".vbproj",
        ".fsproj", ".nuspec", ".opam", ".app.src",
    ]),
    (Role::Lockfile, Kind::Filename, &[
        "apm.lock.yaml", "apm.lock", "Brewfile.lock.json", "buf.lock", "Cargo.lock", "Cartfile.resolved", "Podfile.lock",
        "composer.lock", "conan.lock", "conda-lock.yml", "cpanfile.snapshot", "renv.lock", "shard.lock", "go.sum",
        "go.graph", "go.mod.graph", "go.modgraph", "Godeps.json", "glide.lock", "Gopkg.lock", "vendor.json",
        "go-resolved-dependencies.json", "gb_manifest", "stack.yaml.lock", "cabal.config", "cabal.project.freeze",
        "Chart.lock", "requirements.lock", "mix.lock", "Manifest.toml", "lake-manifest.json", "gradle.lockfile",
        "gradle-dependencies-q.txt", "verification-metadata.xml", "dependencies.lock", "gradle-html-dependency-report.js",
        "maven-resolved-dependencies.txt", "maven.graph.json", "flake.lock", "bun.lock", "deno.lock",
        "package-lock.json", "npm-shrinkwrap.json", "npm-ls.json", "pnpm-lock.yaml", "yarn.lock", "packages.lock.json",
        "paket.lock", "project.assets.json", "project.lock.json", "Project.lock.json", "pubspec.lock",
        "pip-inspect.deplock", "Pipfile.lock", "poetry.lock", "pdm.lock", "uv.lock", "pip-dependency-graph.json",
        "pipdeptree.json", "pipenv.graph.json", "pip-resolved-dependencies.txt", "pylock.toml", "rebar.lock",
        "Package.resolved",
    ]),
    (Role::Lockfile, Kind::Suffix, &["Gemfile.lock", "gems.locked", "vendor/manifest", ".deps.json"]),
    (Role::RegistryConfig, Kind::Filename, &[".npmrc", ".yarnrc.yml", "pip.conf", "pip.ini"]),
];

/// The fork's own path rules: gaps in the corpus for the languages and tools this fork reviews most.
const FORK_RULES: &[(Role, Kind, &[&str])] = &[
    (Role::Lockfile, Kind::Filename, &["bun.lockb", ".terraform.lock.hcl"]),
    (Role::Lockfile, Kind::Suffix, &[".lock"]),
    (Role::RegistryConfig, Kind::Filename, &[".yarnrc", ".pypirc", "bunfig.toml", ".gemrc", "nuget.config", "NuGet.Config"]),
    (Role::Migration, Kind::Directory, &["migrations", "migration"]),
    (Role::Migration, Kind::DirectoryPath, &["db/migrate", "alembic/versions", "db/changelog", "flyway", "liquibase"]),
    (Role::Generated, Kind::Directory, &["__snapshots__", "dist"]),
    (Role::Generated, Kind::Suffix, &[".snap", ".g.dart", ".freezed.dart", ".map", ".pb.h", ".pb.cc", ".pb.rs"]),
    (Role::Generated, Kind::Contains, &[".generated."]),
    (Role::Test, Kind::Suffix, &[
        ".test.tsx", ".test.jsx", ".test.mjs", ".test.cjs", ".test.mts", ".spec.tsx", ".spec.jsx", ".spec.mjs",
        ".spec.mts", "Test.java", "Tests.java", "Test.kt", "Tests.kt", "Tests.cs", "Test.cs", "Tests.swift",
        "Test.swift", "_spec.rb", "_test.rb", "_test.dart", "_test.exs", "_test.rs", "_test.c", "_test.cc",
        "_test.cpp", "Test.php", ".bats",
    ]),
    (Role::Test, Kind::Directory, &["e2e", "specs", "testing", "integration_tests", "androidTest"]),
    (Role::Ci, Kind::DirectoryPath, &[".github/actions", ".gitlab", ".woodpecker"]),
    (Role::Ci, Kind::Filename, &["bitbucket-pipelines.yml", "cloudbuild.yaml", "cloudbuild.yml", "appveyor.yml",
        ".appveyor.yml", "codecov.yml", ".codecov.yml"]),
    (Role::Build, Kind::Filename, &[
        "Dockerfile", "Containerfile", "docker-compose.yml", "docker-compose.yaml", "compose.yml", "compose.yaml",
        ".dockerignore", "build.rs", "BUILD", "BUILD.bazel", "WORKSPACE", "WORKSPACE.bazel", "justfile", "Justfile",
        "Taskfile.yml", "Vagrantfile", "PKGBUILD", "APKBUILD", "Earthfile", "Tiltfile", "Procfile",
    ]),
    (Role::Build, Kind::Prefix, &["Dockerfile.", "docker-compose.", "vite.config.", "vitest.config.",
        "webpack.config.", "rollup.config.", "babel.config.", "esbuild.config.", "tsup.config.", "next.config.",
        "nuxt.config.", "svelte.config.", "astro.config.", "metro.config.", "jest.config.", "playwright.config.",
        "karma.conf."]),
    (Role::Build, Kind::Suffix, &[".bzl", ".cmake", ".mk", ".gradle", ".gradle.kts"]),
    (Role::Configuration, Kind::Filename, &[
        ".editorconfig", ".env.example", ".env.sample", ".env.template", ".nvmrc", ".node-version",
        ".python-version", ".ruby-version", "rust-toolchain", "rust-toolchain.toml", "rustfmt.toml",
        ".rustfmt.toml", "clippy.toml", ".clippy.toml", "deny.toml", ".gitmodules", ".pre-commit-config.yaml",
        "biome.json", "biome.jsonc", ".golangci.yml", ".golangci.yaml", ".flake8", "mypy.ini", "pytest.ini", "tox.ini",
        "ruff.toml", ".ruff.toml", ".rubocop.yml", ".swiftlint.yml", ".browserslistrc", "renovate.json", ".mailmap",
        "CODEOWNERS", "dependabot.yml", "dependabot.yaml", ".prettierignore", ".eslintignore", ".npmignore",
    ]),
    (Role::Configuration, Kind::Prefix, &["tsconfig.", "tsconfig-", "jsconfig.", ".eslintrc", "eslint.config.",
        ".prettierrc", "prettier.config.", ".stylelintrc", "stylelint.config.", "tailwind.config.",
        "postcss.config.", ".babelrc", ".swcrc", "commitlint.config.", ".lintstagedrc", ".markdownlint"]),
    (Role::Configuration, Kind::Directory, &[".vscode", ".idea", ".devcontainer", ".husky", ".cargo", ".github"]),
    (Role::Configuration, Kind::Suffix, &[".conf.json"]),
    (Role::Documentation, Kind::DirectoryPath, &[".github/ISSUE_TEMPLATE", ".github/DISCUSSION_TEMPLATE"]),
    (Role::Documentation, Kind::Prefix, &["PULL_REQUEST_TEMPLATE", "pull_request_template"]),
    (Role::Prose, Kind::Suffix, &[".md", ".mdx", ".markdown", ".rst", ".adoc", ".asciidoc", ".rdoc", ".org"]),
];

struct Rules {
    rules: Vec<Rule>,
}

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| {
        let mut rules: Vec<Rule> = serde_json::from_str(include_str!("roles.json")).expect("roles.json parses");
        rules.retain(|r| !DROPPED_ROLES_RULES.contains(&r.id.as_str()));
        for r in &mut rules {
            if r.role == Role::Generated && r.subtype.as_deref() == Some("lockfile") {
                r.role = Role::Lockfile;
            }
        }
        for (source, table) in [("manifests", MANIFESTS), ("fork", FORK_RULES)] {
            for (role, kind, patterns) in table {
                for pattern in *patterns {
                    rules.push(Rule {
                        id: format!("{}.{pattern}", role_name(*role)),
                        kind: *kind,
                        pattern: pattern.to_string(),
                        role: *role,
                        subtype: None,
                        extensions: Vec::new(),
                        source: source.into(),
                    });
                }
            }
        }
        Rules { rules }
    })
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Source => "source",
        Role::Test => "test",
        Role::Fixture => "fixture",
        Role::Example => "example",
        Role::Benchmark => "benchmark",
        Role::Fuzz => "fuzz",
        Role::Vendor => "vendor",
        Role::Generated => "generated",
        Role::BuildOutput => "build-output",
        Role::Cache => "cache",
        Role::Documentation => "documentation",
        Role::Legal => "legal",
        Role::Build => "build",
        Role::Ci => "ci",
        Role::Packaging => "packaging",
        Role::Tooling => "tooling",
        Role::Configuration => "configuration",
        Role::Minified => "minified",
        Role::Lockfile => "lockfile",
        Role::Manifest => "manifest",
        Role::RegistryConfig => "registry-config",
        Role::Migration => "migration",
        Role::Prose => "prose",
    }
}

/// Where a path rule placed a file: its class, the deciding rule's id (`roles:…`, `manifests:…`, `fork:…`) and the
/// path component it matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathMatch {
    pub class: Class,
    pub rule: String,
    pub matched: String,
}

/// git-pkgs/roles `packagePathState`: under `src/{main,test}/{java,kotlin,scala,groovy}/` directory names are a
/// package namespace, so `example/` there is not an examples folder.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PackagePath {
    None,
    Source,
    SourceSet,
    Namespace,
}

impl PackagePath {
    fn enter(self, name: &str) -> PackagePath {
        match (self, name) {
            (PackagePath::Namespace, _) => PackagePath::Namespace,
            (_, "src") => PackagePath::Source,
            (PackagePath::Source, "main" | "test") => PackagePath::SourceSet,
            (PackagePath::Source | PackagePath::SourceSet, "java" | "kotlin" | "scala" | "groovy") => {
                PackagePath::Namespace
            }
            _ => PackagePath::None,
        }
    }
}

fn eq_fold(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn ends_with_fold(name: &str, suffix: &str) -> bool {
    name.len() >= suffix.len()
        && name.is_char_boundary(name.len() - suffix.len())
        && eq_fold(&name[name.len() - suffix.len()..], suffix)
}

fn extension_in(ext: &str, extensions: &[String]) -> bool {
    extensions.iter().any(|e| eq_fold(ext, e))
}

fn prefix_fold_matches(base: &str, rule: &Rule) -> bool {
    let p = &rule.pattern;
    if base.len() < p.len() || !base.is_char_boundary(p.len()) || !eq_fold(&base[..p.len()], p) {
        return false;
    }
    if base.len() > p.len() && !p.ends_with('_') && !matches!(base.as_bytes()[p.len()], b'.' | b'-' | b'_') {
        return false;
    }
    rule.extensions.is_empty() || base.rfind('.').is_some_and(|i| extension_in(&base[i..], &rule.extensions))
}

fn file_matches(base: &str, rule: &Rule) -> bool {
    match rule.kind {
        Kind::Filename => base == rule.pattern,
        Kind::StemFold => {
            let (stem, ext) = base.find('.').map_or((base, ""), |i| (&base[..i], &base[i..]));
            eq_fold(stem, &rule.pattern) && extension_in(ext, &rule.extensions)
        }
        Kind::PrefixFold => prefix_fold_matches(base, rule),
        Kind::Suffix => base.ends_with(rule.pattern.as_str()),
        Kind::SuffixFold => ends_with_fold(base, &rule.pattern),
        Kind::Prefix => base.starts_with(rule.pattern.as_str()),
        Kind::Contains => base.contains(rule.pattern.as_str()),
        Kind::Directory | Kind::DirectoryFold | Kind::DirectoryPath => false,
    }
}

fn dir_matches(name: &str, full: &str, rule: &Rule, package: PackagePath) -> bool {
    match rule.kind {
        Kind::Directory => name == rule.pattern && !(package == PackagePath::Namespace && rule.role == Role::Example),
        Kind::DirectoryFold => eq_fold(name, &rule.pattern),
        Kind::DirectoryPath => full == rule.pattern || full.ends_with(&format!("/{}", rule.pattern)),
        _ => false,
    }
}

/// git-pkgs/manifests' custom matchers, by full path.
fn custom_role(path: &str) -> Option<(Role, &'static str)> {
    let (dir, base) = path.rsplit_once('/').unwrap_or(("", path));
    let dir_base = dir.rsplit('/').next().unwrap_or(dir);
    let in_dir = |d: &str| dir == d || dir.ends_with(&format!("/{d}"));
    if matches!(base, "config" | "config.toml") && in_dir(".cargo") {
        return Some((Role::RegistryConfig, "manifests.registry-config.cargo-config"));
    }
    if base == "config" && in_dir(".bundle") {
        return Some((Role::RegistryConfig, "manifests.registry-config.bundle-config"));
    }
    if path == ".github/workflows/actions.lock" || path.ends_with("/.github/workflows/actions.lock") {
        return Some((Role::Lockfile, "manifests.lockfile.actions-lock"));
    }
    if base.starts_with("pylock.") && base.ends_with(".toml") && base.matches('.').count() == 2 && base.len() > 13 {
        return Some((Role::Lockfile, "manifests.lockfile.pylock"));
    }
    if base.starts_with("dependencies-") && base.ends_with(".dot") {
        return Some((Role::Lockfile, "manifests.lockfile.sbt-dot"));
    }
    let requirements_dir = dir_base == "requirements";
    if (base.contains("requirements") && (base.ends_with(".txt") || base.ends_with(".in")))
        || (requirements_dir && (base.ends_with(".txt") || base.ends_with(".in")))
    {
        return Some((Role::Manifest, "manifests.manifest.requirements"));
    }
    if base.starts_with("Package@swift-") && base.ends_with(".swift") {
        return Some((Role::Manifest, "manifests.manifest.package-swift"));
    }
    if base == "CONTROL" && dir.rsplit('/').nth(1) == Some("ports") {
        return Some((Role::Manifest, "manifests.manifest.vcpkg-control"));
    }
    None
}

/// Every (role, rule id, matched path) the path rules give `path`, a repo-relative file path with `/` separators.
fn matches(path: &str) -> Vec<(Role, String, String)> {
    let rules = &rules().rules;
    let mut out = Vec::new();
    let mut package = PackagePath::None;
    let mut start = 0;
    for (i, ch) in path.char_indices() {
        if ch != '/' {
            continue;
        }
        let name = &path[start..i];
        let full = &path[..i];
        package = package.enter(name);
        for r in rules.iter().filter(|r| dir_matches(name, full, r, package)) {
            out.push((r.role, format!("{}:{}", r.source, r.id), full.to_string()));
        }
        start = i + 1;
    }
    let base = &path[start..];
    if !base.is_empty() {
        for r in rules.iter().filter(|r| file_matches(base, r)) {
            out.push((r.role, format!("{}:{}", r.source, r.id), path.to_string()));
        }
    }
    if let Some((role, id)) = custom_role(path) {
        out.push((role, id.replacen('.', ":", 1), path.to_string()));
    }
    out
}

/// The class path rules give `path`, or `None` when no rule matched. `deny` lists classes `.gitattributes`
/// switched off for this path (`linguist-generated=false`…); rules for those are skipped.
pub fn classify_path(path: &str, deny: &[Class]) -> Option<PathMatch> {
    let found = matches(path);
    PRECEDENCE.iter().filter(|(_, class)| !deny.contains(class)).find_map(|(roles, class)| {
        found.iter().find(|(role, _, _)| roles.contains(role)).map(|(_, rule, matched)| PathMatch {
            class: *class,
            rule: rule.clone(),
            matched: matched.clone(),
        })
    })
}

/// Whether a path uses significant indentation, so "whitespace only" must not ignore leading whitespace.
pub fn indentation_sensitive(path: &str) -> bool {
    let base = path.rsplit('/').next().unwrap_or(path);
    let ext = base.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    matches!(
        ext,
        "py" | "pyi" | "yml" | "yaml" | "haml" | "slim" | "pug" | "jade" | "coffee" | "nim" | "sass" | "styl" | "fs"
            | "fsx" | "elm" | "hs" | "mk"
    ) || matches!(base, "Makefile" | "makefile" | "GNUmakefile")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(path: &str) -> Option<Class> {
        classify_path(path, &[]).map(|m| m.class)
    }

    #[test]
    fn corpus_loads_with_every_kind() {
        let rules = &rules().rules;
        assert!(rules.len() > 400, "{}", rules.len());
        assert!(rules.iter().all(|r| !r.pattern.is_empty()));
    }

    #[test]
    fn roles_rules() {
        let cases = [
            ("vendor/github.com/x/y.go", Class::Vendored),
            ("node_modules/a/index.js", Class::Vendored),
            ("api/foo.pb.go", Class::Generated),
            ("static/app.min.js", Class::Generated),
            (".github/workflows/ci.yml", Class::Ci),
            ("Jenkinsfile", Class::Ci),
            ("pkg/foo/foo_test.go", Class::Test),
            ("tests/test_api.py", Class::Test),
            ("src/test/java/a/B.java", Class::Test),
            ("testdata/case.json", Class::Test),
            ("docs/guide/index.html", Class::Docs),
            ("LICENSE", Class::Docs),
            ("README", Class::Docs),
            ("CMakeLists.txt", Class::Build),
            ("Makefile", Class::Build),
            ("scripts/release.sh", Class::Build),
            ("config/app.yml", Class::Config),
            ("src/lib.rs", Class::Source),
            ("examples/demo/main.go", Class::Source),
        ];
        for (path, want) in cases {
            assert_eq!(class(path), Some(want), "{path}");
        }
    }

    #[test]
    fn manifests_and_lockfiles() {
        let cases = [
            ("Cargo.toml", Class::Manifest),
            ("web/package.json", Class::Manifest),
            ("requirements/dev.txt", Class::Manifest),
            ("dev-requirements.in", Class::Manifest),
            ("App.csproj", Class::Manifest),
            ("Cargo.lock", Class::Lockfile),
            ("pnpm-lock.yaml", Class::Lockfile),
            ("go.sum", Class::Lockfile),
            ("sub/Gemfile.lock", Class::Lockfile),
            ("bun.lockb", Class::Lockfile),
            ("infra/.terraform.lock.hcl", Class::Lockfile),
            ("pylock.dev.toml", Class::Lockfile),
        ];
        for (path, want) in cases {
            assert_eq!(class(path), Some(want), "{path}");
        }
    }

    #[test]
    fn registry_configs_are_never_skimmed() {
        for path in [".npmrc", "web/.yarnrc.yml", "pip.conf", ".cargo/config.toml", "a/.bundle/config"] {
            assert_eq!(class(path), Some(Class::Config), "{path}");
        }
    }

    #[test]
    fn left_out_patterns_stay_out() {
        assert_eq!(class("chef/metadata.json"), None);
        assert_eq!(class("nix/sources.json"), None);
        assert_eq!(class("project-test.xml"), None);
        assert_eq!(class("rpm/app.spec"), None);
        // `features/` is ordinary source in front ends.
        assert_eq!(class("src/features/claude/chat.tsx"), Some(Class::Source));
    }

    #[test]
    fn fork_rules() {
        let cases = [
            ("db/migrate/20240101_add_users.rb", Class::Migration),
            ("server/migrations/0001_init.sql", Class::Migration),
            ("src/api/client.generated.ts", Class::Generated),
            ("alembic/versions/abc_add.py", Class::Migration),
            ("src/__snapshots__/a.test.ts.snap", Class::Generated),
            ("dist/index.js", Class::Generated),
            ("lib/model.freezed.dart", Class::Generated),
            ("src/components/a.test.tsx", Class::Test),
            ("app/src/test/FooTest.java", Class::Test),
            ("spec/models/user_spec.rb", Class::Test),
            ("tsconfig.node.json", Class::Config),
            (".eslintrc.cjs", Class::Config),
            (".editorconfig", Class::Config),
            ("Dockerfile.dev", Class::Build),
            ("src-tauri/build.rs", Class::Build),
            ("vite.config.ts", Class::Build),
            (".github/actions/setup/action.yml", Class::Ci),
            (".github/ISSUE_TEMPLATE/bug.yml", Class::Docs),
            (".github/dependabot.yml", Class::Config),
            (".github/FUNDING.yml", Class::Config),
            ("src-tauri/tauri.dev.conf.json", Class::Config),
            ("src/README.md", Class::Docs),
            ("CHANGELOG.md", Class::Docs),
        ];
        for (path, want) in cases {
            assert_eq!(class(path), Some(want), "{path}");
        }
    }

    #[test]
    fn precedence_picks_one_class() {
        // Lockfile beats the roles corpus' `generated` and the tests folder.
        assert_eq!(class("tests/fixtures/yarn.lock"), Some(Class::Lockfile));
        // A test inside a source folder is a test; a fixture under vendor is vendored.
        assert_eq!(class("src/foo.test.ts"), Some(Class::Test));
        assert_eq!(class("vendor/x/testdata/a.txt"), Some(Class::Vendored));
        // Markdown inside tests is test data.
        assert_eq!(class("tests/fixtures/readme.md"), Some(Class::Test));
        // A manifest beats the build and packaging roles.
        assert_eq!(class("pom.xml"), Some(Class::Manifest));
    }

    #[test]
    fn denied_classes_fall_through() {
        let m = classify_path("dist/app.js", &[Class::Generated]);
        assert_eq!(m, None);
        let m = classify_path("vendor/lib/a.md", &[Class::Vendored]).unwrap();
        assert_eq!(m.class, Class::Docs);
    }

    #[test]
    fn rule_ids_name_their_source() {
        let m = classify_path("Cargo.lock", &[]).unwrap();
        assert!(m.rule.starts_with("roles:") || m.rule.starts_with("manifests:"), "{}", m.rule);
        assert_eq!(classify_path(".npmrc", &[]).unwrap().rule, "manifests:registry-config..npmrc");
        assert_eq!(classify_path("a.lock", &[]).unwrap().rule, "fork:lockfile..lock");
    }

    #[test]
    fn java_namespace_example_is_not_an_examples_folder() {
        assert_eq!(class("src/main/java/com/example/App.java"), Some(Class::Source));
    }
}
