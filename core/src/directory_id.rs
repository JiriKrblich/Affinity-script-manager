//! Identity of a watched directory across path reuse and drive changes.
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub enum DirectoryId {
    #[cfg(unix)]
    Inode(u64, u64),
    #[cfg(windows)]
    Windows(u64, [u8; 16]),
    #[cfg(windows)]
    Created(u64),
}

pub fn directory_id(path: &Path) -> Option<DirectoryId> {
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_dir() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(DirectoryId::Inode(metadata.dev(), metadata.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Remote and removable filesystems may not implement FileIdInfo.
        Some(windows_id(path).unwrap_or_else(|| DirectoryId::Created(metadata.creation_time())))
    }
}

#[cfg(windows)]
fn windows_id(path: &Path) -> Option<DirectoryId> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO,
        FILE_READ_ATTRIBUTES, FileIdInfo, GetFileInformationByHandleEx,
    };
    let folder = std::fs::File::options()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut info = FILE_ID_INFO::default();
    // SAFETY: folder owns the handle for the duration of this synchronous call.
    // FileIdInfo writes exactly one FILE_ID_INFO into the supplied buffer.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            folder.as_raw_handle(),
            FileIdInfo,
            (&raw mut info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    (ok != 0 && info.FileId.Identifier != [0; 16]).then_some(DirectoryId::Windows(
        info.VolumeSerialNumber,
        info.FileId.Identifier,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn identity_tracks_the_folder_across_rename_and_path_reuse() {
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("Scripts");
        let moved = temp.path().join("Previous");
        assert_eq!(directory_id(&original), None);
        fs::create_dir(&original).unwrap();
        let first = directory_id(&original).unwrap();
        let script = original.join("Test.js");
        fs::write(&script, "one").unwrap();
        assert_eq!(directory_id(&script), None);
        assert_eq!(directory_id(&original).as_ref(), Some(&first));
        fs::rename(&original, &moved).unwrap();
        assert_eq!(directory_id(&moved).as_ref(), Some(&first));
        fs::create_dir(&original).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES,
            };
            let created = moved.metadata().unwrap().created().unwrap();
            let folder = fs::File::options()
                .access_mode(FILE_WRITE_ATTRIBUTES)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(&original)
                .unwrap();
            folder
                .set_times(fs::FileTimes::new().set_created(created))
                .unwrap();
            assert_eq!(original.metadata().unwrap().created().unwrap(), created);
        }
        assert_ne!(directory_id(&original).unwrap(), first);
    }
}
