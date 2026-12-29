//! Проверки реализации файлового интерфейса для ОС.
//!
//! Используют реальные временные файлы для проверки режимов открытия, записи по смещению, синхронизации и блокировок.

use std::{ffi::OsString, fs, io, path::PathBuf};

use super::{BlockingFileSystem, FileMode, SyncFileSystem, SyncStorageFile};

/// Проверяет код и путь в ошибке открытия отсутствующего файла.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn open__reports_missing_file_code_and_path() -> io::Result<()> {

  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let path: PathBuf = directory.path()
                               .join("missing");
  let file_system: BlockingFileSystem = BlockingFileSystem;

  //
  //
  let error: io::Error = file_system.open(&path, FileMode::Read)
                                    .err()
                                    .unwrap();
  //
  //

  assert_eq!(error.kind(), io::ErrorKind::NotFound);
  let detail: &db7_err::DbError = db7_err::find_db_error(&error).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::IoNotFound);
  assert!(matches!(&detail.parameters()[0], db7_err::ErrorParameter::Path { name: "path", value } if value == &path));
  assert!(error.to_string()
               .contains(&path.display()
                              .to_string()));
  Ok(())
}

/// Проверяет запись и чтение со смещением, нули после расширения и ошибку чтения с конца файла.
#[test]
#[rustfmt::skip]
fn writes_and_reads_real_file_at_offsets() -> io::Result<()> {

  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let file_system: BlockingFileSystem = BlockingFileSystem;
  let path: PathBuf = directory.path()
                               .join("segments");
  let file: Box<dyn SyncStorageFile> = file_system.open(&path, FileMode::CreateNew)?;

  let mut bytes: [u8; 4] = [0; 4];

  //
  //
  file.write_all_at(2, b"abc")?;
  file.set_len(6)?;
  file.sync_data()?;
  file.sync_all()?;
  file_system.sync_directory(directory.path())?;
  drop(file);
  let reopened: Box<dyn SyncStorageFile> = file_system.open(&path, FileMode::Read)?;
  reopened.read_exact_at(1, &mut bytes)?;
  let end_of_file: io::Result<()> = reopened.read_exact_at(6, &mut [0]);
  //
  //

  assert_eq!(reopened.size_bytes()?, 6);
  assert_eq!(&bytes, b"\0abc");
  assert_eq!(fs::read(path)?, b"\0\0abc\0");

  let end_of_file: io::Error = end_of_file.unwrap_err();
  assert_eq!(end_of_file.kind(), io::ErrorKind::UnexpectedEof);
  let detail: &db7_err::DbError = db7_err::find_db_error(&end_of_file).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::IoUnexpectedEof);
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "offset", value: 6 }));
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "size", value: 1 }));
  Ok(())
}

/// Проверяет, что перечисление каталога возвращает только имена его непосредственных записей.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn read_dir_names__returns_immediate_entry_names() -> io::Result<()> {

  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let file_system: BlockingFileSystem = BlockingFileSystem;
  fs::write(directory.path()
                     .join("75.meta"),
            b"meta")?;

  let nested: PathBuf = directory.path()
                                 .join("nested");
  fs::create_dir(&nested)?;
  fs::write(nested.join("75.0"), b"data")?;

  //
  //
  let mut names: Vec<OsString> = file_system.read_dir_names(directory.path())?;
  //
  //

  names.sort_unstable();
  assert_eq!(names, ["75.meta", "nested"]);
  Ok(())
}

/// Проверяет, что создание нового файла отклоняет существующий путь, а открытие с созданием сохраняет его содержимое.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn open__does_not_truncate_existing_files_in_creation_modes() -> io::Result<()> {

  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let file_system: BlockingFileSystem = BlockingFileSystem;
  let path: PathBuf = directory.path()
                               .join("75.meta");
  fs::write(&path, b"meta")?;

  //
  //
  let duplicate: Option<io::ErrorKind> = file_system.open(&path, FileMode::CreateNew)
                                                    .err()
                                                    .map(|error: io::Error| error.kind());
  let existing: Box<dyn SyncStorageFile> = file_system.open(&path, FileMode::CreateIfMissing)?;
  //
  //

  assert_eq!(duplicate, Some(io::ErrorKind::AlreadyExists));

  assert_eq!(existing.size_bytes()?, 4);
  assert_eq!(fs::read(path)?, b"meta");
  Ok(())
}

/// Проверяет, что ОС отклоняет вторую монопольную блокировку и разрешает её после закрытия первого дескриптора.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn try_lock__releases_exclusive_lock_when_owner_closes() -> io::Result<()> {

  let directory: tempfile::TempDir = tempfile::tempdir()?;
  let file_system: BlockingFileSystem = BlockingFileSystem;
  let path: PathBuf = directory.path()
                               .join("75.meta");

  let owner: Box<dyn SyncStorageFile> = file_system.open(&path, FileMode::CreateNew)?;
  let other: Box<dyn SyncStorageFile> = file_system.open(&path, FileMode::ReadWrite)?;

  //
  //
  owner.try_lock()?;
  let occupied: io::Result<()> = other.try_lock();
  drop(owner);
  let released: io::Result<()> = other.try_lock();
  //
  //

  assert_eq!(occupied.unwrap_err()
                     .kind(),
             io::ErrorKind::WouldBlock);
  assert!(released.is_ok());
  Ok(())
}
