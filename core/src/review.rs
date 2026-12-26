//! An explicit run request applies to exactly the source shown in the dialog.
#[derive(Debug, PartialEq)]
pub enum Review {
    Ready(String),
    Changed(String),
    ReadError(String),
}

pub fn check(displayed: &str, current: Result<String, String>) -> Review {
    match current {
        Ok(source) if !source.trim().is_empty() && source == displayed => Review::Ready(source),
        Ok(source) => Review::Changed(source),
        Err(error) => Review::ReadError(error),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::library::Library;
    #[test]
    fn editing_after_review_requires_a_second_confirmation() {
        let folder = tempfile::tempdir().unwrap();
        let lib = Library::open(folder.path()).unwrap();
        let file = "run.js";
        let read = || lib.read(file).map_err(|e| e.to_string());
        lib.save(file, "// v1", None).unwrap();
        let displayed = read().unwrap();
        lib.save(file, "// v2", Some(&displayed)).unwrap();
        let Review::Changed(new) = check(&displayed, read()) else {
            panic!("stale source was accepted")
        };
        assert_eq!(check(&new, read()), Review::Ready("// v2".into()));
        std::fs::remove_file(folder.path().join(file)).unwrap();
        assert!(matches!(check(&new, read()), Review::ReadError(_)));
        assert!(matches!(check("", Ok(String::new())), Review::Changed(_)));
    }
}
