//! Which source file a test covers, ported from git-pkgs/review `testSubject` (split.go, MIT; see NOTICE): strip the
//! test affixes from the test's name, then pick the one non-test file with that stem whose directories share the
//! longest tail with the test's (test folders ignored). A tie pairs nothing.

const TEST_AFFIXES: &[&str] = &["_test", ".test", ".spec", "_spec", "-test", "-spec", "Test", "Tests", "Spec"];
const TEST_DIRS: &[&str] = &["test", "tests", "spec", "specs", "__tests__", "testing"];

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// The name without its last extension, as Go's `strings.TrimSuffix(base, path.Ext(base))`.
fn stem(base: &str) -> &str {
    match base.rfind('.') {
        Some(i) => &base[..i],
        None => base,
    }
}

fn dir_tokens(dir: &str) -> Vec<&str> {
    dir.split('/').filter(|p| !p.is_empty() && *p != "." && !TEST_DIRS.contains(p)).collect()
}

fn common_suffix(a: &[&str], b: &[&str]) -> usize {
    a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count()
}

/// The index in `others` of the file `test` covers. `others` are the change's non-test paths.
pub fn subject_of(test: &str, others: &[&str]) -> Option<usize> {
    let (dir, base) = split(test);
    let own = stem(base);
    let mut subject = own.strip_prefix("test_").unwrap_or(own);
    for affix in TEST_AFFIXES {
        subject = subject.strip_suffix(affix).unwrap_or(subject);
    }
    if subject == own || subject.is_empty() {
        return None;
    }
    let test_dir = dir_tokens(dir);
    let (mut best, mut best_score, mut tied) = (None, -1i64, false);
    for (i, other) in others.iter().enumerate() {
        let (other_dir, other_base) = split(other);
        if stem(other_base) != subject {
            continue;
        }
        let score = if other_dir == dir {
            test_dir.len() as i64 + 1
        } else {
            common_suffix(&test_dir, &dir_tokens(other_dir)) as i64
        };
        if score > best_score {
            (best, best_score, tied) = (Some(i), score, false);
        } else if score == best_score {
            tied = true;
        }
    }
    if tied {
        None
    } else {
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_by_stem_and_directory() {
        let others = ["src/lib/diff.ts", "src/lib/api.ts", "pkg/store/store.go"];
        assert_eq!(subject_of("src/lib/diff.test.ts", &others), Some(0));
        assert_eq!(subject_of("pkg/store/store_test.go", &others), Some(2));
        assert_eq!(subject_of("tests/test_api.py", &["api.py"]), Some(0));
        assert_eq!(subject_of("src/test/java/a/FooTest.java", &["src/main/java/a/Foo.java"]), Some(0));
    }

    #[test]
    fn ties_and_non_tests_pair_nothing() {
        assert_eq!(subject_of("tests/util_test.py", &["a/util.py", "b/util.py"]), None);
        assert_eq!(subject_of("src/diff.ts", &["src/diff.ts"]), None);
        assert_eq!(subject_of("src/a.test.ts", &["src/b.ts"]), None);
    }

    #[test]
    fn closer_directory_wins() {
        let others = ["web/src/store.ts", "app/src/store.ts"];
        assert_eq!(subject_of("app/src/store.test.ts", &others), Some(1));
    }
}
