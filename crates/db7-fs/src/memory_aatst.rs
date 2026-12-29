//! Проверки файловой системы в памяти.
//!
//! Проверяют режимы открытия, права доступа, изменение длины, блокировки и сохранение открытых дескрипторов при переименовании.

use std::{ffi::OsString, io, path::PathBuf};

use super::{FileMode, MemoryFileSystem, SyncFileSystem, SyncStorageFile};

/// Проверяет ошибки открытия отсутствующего и уже созданного файла, а также сохранение данных при открытии на запись.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn open__honors_creation_modes_without_truncating() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let path: PathBuf = fs.directory()
                        .join("segments");

  //
  //
  let missing: Option<io::ErrorKind> = fs.open(&path, FileMode::Read)
                                         .err()
                                         .map(|error: io::Error| error.kind());
  let file: Box<dyn SyncStorageFile> = fs.open(&path, FileMode::CreateNew)?;
  file.write_all_at(0, b"abc")?;
  let duplicate: Option<io::ErrorKind> = fs.open(&path, FileMode::CreateNew)
                                           .err()
                                           .map(|error: io::Error| error.kind());
  let reopened: Box<dyn SyncStorageFile> = fs.open(&path, FileMode::CreateIfMissing)?;
  //
  //

  assert_eq!(missing, Some(io::ErrorKind::NotFound));
  assert_eq!(duplicate, Some(io::ErrorKind::AlreadyExists));

  assert_eq!(reopened.size_bytes()?, 3);
  assert_eq!(fs.read(&path)?, b"abc");
  Ok(())
}

/// Проверяет, что права открытого дескриптора ограничивают чтение, запись и изменение размера.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn open__enforces_handle_access_modes() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let path: PathBuf = fs.directory()
                        .join("segments");
  fs.write(&path, b"abc")?;

  let reader: Box<dyn SyncStorageFile> = fs.open(&path, FileMode::Read)?;
  let writer: Box<dyn SyncStorageFile> = fs.open(&path, FileMode::Write)?;
  let mut byte: [u8; 1] = [0];

  //
  //
  let write: io::Result<()> = reader.write_all_at(0, b"x");
  let resize: io::Result<()> = reader.set_len(1);
  let read: io::Result<()> = writer.read_exact_at(0, &mut byte);
  //
  //

  assert_eq!(write.unwrap_err()
                  .kind(),
             io::ErrorKind::PermissionDenied);
  assert_eq!(resize.unwrap_err()
                   .kind(),
             io::ErrorKind::PermissionDenied);
  assert_eq!(read.unwrap_err()
                 .kind(),
             io::ErrorKind::PermissionDenied);

  assert_eq!(fs.read(&path)?, b"abc");
  Ok(())
}

/// Проверяет запись по смещению и заполнение нулями промежутка между старым концом файла и новыми данными.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn write_all_at__zero_fills_gap_and_preserves_existing_bytes() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let path: PathBuf = fs.directory()
                        .join("segments");
  fs.write(&path, [1, 2])?;

  let writer: Box<dyn SyncStorageFile> = fs.open(&path, FileMode::Write)?;

  //
  //
  writer.write_all_at(4, &[3, 4])?;
  //
  //

  assert_eq!(fs.read(&path)?, [1, 2, 0, 0, 3, 4]);
  Ok(())
}

/// Проверяет, что после усечения чтение за концом файла возвращает ошибку, а повторное расширение заполняется нулями.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn set_len__discards_truncated_bytes_and_zero_fills_extension() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let path: PathBuf = fs.directory()
                        .join("segments");
  fs.write(&path, [1, 2, 3, 4])?;

  let file: Box<dyn SyncStorageFile> = fs.open(&path, FileMode::ReadWrite)?;
  let mut bytes: [u8; 2] = [0; 2];

  //
  //
  file.set_len(2)?;
  let past_end: io::Result<()> = file.read_exact_at(1, &mut bytes);
  file.set_len(4)?;
  //
  //

  let past_end: io::Error = past_end.unwrap_err();
  assert_eq!(past_end.kind(), io::ErrorKind::UnexpectedEof);
  let detail: &db7_err::DbError = db7_err::find_db_error(&past_end).unwrap();
  assert_eq!(detail.code(), db7_err::ErrorCode::IoUnexpectedEof);
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Path { name: "path", value: path.clone() }));
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "offset", value: 1 }));
  assert!(detail.parameters()
                .contains(&db7_err::ErrorParameter::Unsigned { name: "size", value: 2 }));

  assert_eq!(fs.read(&path)?, [1, 2, 0, 0]);
  Ok(())
}

/// Проверяет, что второй дескриптор получает отказ, пока первый удерживает монопольную блокировку.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn try_lock__releases_exclusive_lock_when_owner_closes() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let path: PathBuf = fs.directory()
                        .join("75.meta");
  let owner: Box<dyn SyncStorageFile> = fs.open(&path, FileMode::CreateNew)?;
  let other: Box<dyn SyncStorageFile> = fs.open(&path, FileMode::ReadWrite)?;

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

/// Проверяет, что после переименования старое имя исчезает, а открытый дескриптор по-прежнему читает тот же файл.
#[test]
#[expect(non_snake_case, reason = "project convention separates method and behavior with two underscores")]
#[rustfmt::skip]
fn rename__updates_directory_and_preserves_open_handle() -> io::Result<()> {

  let fs: MemoryFileSystem = MemoryFileSystem::default();
  let original: PathBuf = fs.directory()
                            .join("original");
  let renamed: PathBuf = fs.directory()
                           .join("renamed");
  fs.write(&original, b"abc")?;

  let open: Box<dyn SyncStorageFile> = fs.open(&original, FileMode::ReadWrite)?;

  //
  //
  fs.rename(&original, &renamed)?;
  //
  //

  let names: Vec<OsString> = fs.read_dir_names(fs.directory())?;
  assert_eq!(names, ["renamed"]);
  assert_eq!(fs.read(&original)
               .unwrap_err()
               .kind(),
             io::ErrorKind::NotFound);
  assert_eq!(fs.read(&renamed)?, b"abc");

  let mut bytes: [u8; 3] = [0; 3];
  open.read_exact_at(0, &mut bytes)?;
  assert_eq!(&bytes, b"abc");
  Ok(())
}
