//! Images and videos in the Info tab. Images are written as NetLogo 7's Info Tab Guide writes
//! them: `![alt](file:path)` for a file relative to the model's folder (spaces as `%20`), and
//! `![alt](name)` or `<img src="name">` for an image bundled in the model (the `<resources>`
//! section, NetLogo's Resource Manager). Logos also shows the bare form as a file beside the model
//! when the model has no resource of that name; NetLogo 7.0.4 itself does not (checked: its Info
//! tab loads `file:info/x.png` and not `info/x.png`), so a model that must show its pictures in
//! NetLogo too writes `file:`. A video is written the same way, as a file beside the
//! model or a bundled resource; NetLogo's Info tab shows no videos, so there it is a missing
//! image. Images come back as `data:` addresses and videos as their bytes, which the page shows
//! as a `blob:` address, since the page can't read the model's folder. Images and videos on the
//! web, and YouTube and Vimeo players, the page loads itself (`app/src/infomarkdown.ts`).

use std::path::{Path, PathBuf};

use base64::Engine as _;
use logos_nlogox::Nlogox;

/// The most an image or a video may be, so a wrong path can't fill the app's memory.
const LIMIT: u64 = 200 << 20;

/// The media type of a file's extension, if Logos shows it in the Info tab.
pub fn media_type(extension: &str) -> Option<&'static str> {
    Some(match extension.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "ogv" => "video/ogg",
        _ => return None,
    })
}

/// An image or video the Info tab names: its media type and bytes.
#[derive(Debug, PartialEq)]
pub struct Media {
    pub media_type: &'static str,
    pub bytes: Vec<u8>,
}

/// Reads what `src` names, in the order NetLogo 7 does: `file:` is a file beside the model;
/// anything else without a scheme is a bundled resource (the model's `<resources>`), and when
/// the model has no resource of that name, a file of that name beside the model (the bare form
/// `![alt](info/run.gif)`). `dir` is the model's folder; a path can't leave it.
pub fn read(model: &Nlogox, dir: &Path, src: &str) -> Result<Media, String> {
    let src = src.trim();
    if src.starts_with("http://") || src.starts_with("https://") || src.starts_with("//") {
        return Err("images and videos on the web aren't shown here".into());
    }
    if let Some(path) = src.strip_prefix("file:") {
        return read_beside(dir, &percent_decoded(path));
    }
    let section = model.section("resources");
    let found = section
        .into_iter()
        .flat_map(|s| s.elements())
        .find(|e| e.name == "resource" && model.attribute_value(e, "name").as_deref() == Some(src));
    let Some(e) = found else {
        let decoded = percent_decoded(src);
        return match beside_the_model(dir, &decoded) {
            Ok(path) if path.is_file() => read_beside(dir, &decoded),
            Err(leaves) => Err(leaves),
            Ok(_) => Err(format!(
                "the model has no bundled resource named {src} and no file {decoded} beside it"
            )),
        };
    };
    let extension = model.attribute_value(e, "extension").unwrap_or_default();
    let media_type = media_type(&extension)
        .ok_or_else(|| format!("the resource {src} ({extension}) isn't an image or a video"))?;
    let data: String = model
        .element_text(e)
        .map_err(|e| e.to_string())?
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| format!("the resource {src} isn't Base64: {e}"))?;
    Ok(Media { media_type, bytes })
}

/// A path the Info text names, as a file under the model's folder `dir`: not absolute, no drive,
/// no `..`, and (when it exists) not a link that leads out of the folder.
fn beside_the_model(dir: &Path, relative: &str) -> Result<PathBuf, String> {
    let rel = Path::new(relative);
    let inside = !relative.is_empty()
        && rel.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        });
    if !inside {
        return Err(format!("{relative} isn't inside the model's folder"));
    }
    let path = dir.join(rel);
    if let (Ok(real), Ok(root)) = (path.canonicalize(), dir.canonicalize())
        && !real.starts_with(&root)
    {
        return Err(format!("{relative} leads out of the model's folder"));
    }
    Ok(path)
}

/// Reads an image or video file beside the model.
fn read_beside(dir: &Path, relative: &str) -> Result<Media, String> {
    let path = beside_the_model(dir, relative)?;
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let media_type = media_type(extension)
        .ok_or_else(|| format!("{} isn't an image or a video Logos shows", path.display()))?;
    let size = std::fs::metadata(&path)
        .map_err(|_| format!("there is no file {}", path.display()))?
        .len();
    if size > LIMIT {
        return Err(format!("{} is larger than 200 MB", path.display()));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Media { media_type, bytes })
}

/// What the Info tab gets first: the media type, and an image's `data:` address. A video's
/// bytes are fetched apart, since the content policy plays videos only from `blob:` addresses.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub media_type: &'static str,
    pub address: Option<String>,
}

pub fn shown(m: &Media) -> Shown {
    Shown {
        media_type: m.media_type,
        address: m.media_type.starts_with("image/").then(|| data_address(m)),
    }
}

/// An image as a `data:` address.
pub fn data_address(m: &Media) -> String {
    format!(
        "data:{};base64,{}",
        m.media_type,
        base64::engine::general_purpose::STANDARD.encode(&m.bytes)
    )
}

/// The folder files pasted into a model's Info tab are kept in: beside the model, named for it
/// (`Dust-Bowl files` for `Dust-Bowl.nlogox`), so they go wherever the model's folder goes and
/// the Info text names them relative to the model, as NetLogo's `file:` paths are.
pub fn pasted_folder(model_path: &Path) -> PathBuf {
    let stem = model_path
        .file_stem()
        .map_or_else(|| "model".into(), |s| s.to_string_lossy().into_owned());
    model_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!("{stem} files"))
}

/// Saves a file pasted into the Info tab in [`pasted_folder`], under its own name made safe for
/// any system, and returns the address the Info text names it by (`file:Dust-Bowl%20files/
/// map.png`). Another file with that name gets a number added; the same file pasted again is
/// kept once.
pub fn save_pasted(model_path: &Path, name: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.len() as u64 > LIMIT {
        return Err(format!("{name} is larger than 200 MB"));
    }
    let folder = pasted_folder(model_path);
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let safe = safe.trim().trim_matches('.').trim();
    let safe = if safe.is_empty() { "pasted" } else { safe };
    let (stem, ext) = match safe.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_owned(), format!(".{e}")),
        _ => (safe.to_owned(), String::new()),
    };
    let mut n = 1;
    let path = loop {
        let file = if n == 1 {
            format!("{stem}{ext}")
        } else {
            format!("{stem}-{n}{ext}")
        };
        let path = folder.join(&file);
        match std::fs::read(&path) {
            Ok(old) if old == bytes => break path,
            Ok(_) => n += 1,
            Err(_) => {
                std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                break path;
            }
        }
    };
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let relative = path.strip_prefix(dir).unwrap_or(&path);
    let parts: Vec<String> = relative
        .components()
        .map(|c| percent_encoded(&c.as_os_str().to_string_lossy()))
        .collect();
    Ok(format!("file:{}", parts.join("/")))
}

/// The relative paths of the files the Info text names with `file:` (in Markdown or in an
/// `<img>` tag), decoded, each once.
pub fn files_named(info: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (at, _) in info.match_indices("file:") {
        let rest = &info[at + "file:".len()..];
        let end = rest
            .find(|c: char| c.is_whitespace() || "()\"'<>".contains(c))
            .unwrap_or(rest.len());
        let path = percent_decoded(&rest[..end]);
        if !path.is_empty() && !out.contains(&path) {
            out.push(path);
        }
    }
    for path in video_titles(info) {
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// The files named by `video:` titles, as in `![alt](file:info/still.png "video:info/clip.mp4")`:
/// Logos plays the video in place of the still, so the video goes wherever the model does. The
/// path may also be written with `file:` after the colon; a web address names no file.
fn video_titles(info: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in info.match_indices("video:") {
        let quoted = info[..at]
            .chars()
            .next_back()
            .filter(|c| "\"'(".contains(*c));
        let Some(open) = quoted else { continue };
        let rest = &info[at + "video:".len()..];
        let close = if open == '(' { ')' } else { open };
        let Some(end) = rest.find([close, '\n']) else {
            continue;
        };
        let raw = rest[..end].trim();
        let raw = raw.strip_prefix("file:").unwrap_or(raw);
        if raw.is_empty() || raw.starts_with("//") || raw.contains("://") {
            continue;
        }
        let path = percent_decoded(raw);
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// After Save As to another folder: copies the files the Info text names with relative
/// `file:` paths (those pasted into it, in [`pasted_folder`], and any others) from beside the
/// old model to the same places beside the new one, so the text needs no change. A file that is
/// there already with other contents isn't replaced, and a path that leaves the model's folder
/// (`../`) or names a whole folder isn't followed; what wasn't copied is returned, said plainly.
pub fn follow_save_as(old: &Path, new: &Path, info: &str) -> Vec<String> {
    let (from, to) = (
        old.parent().unwrap_or(Path::new(".")),
        new.parent().unwrap_or(Path::new(".")),
    );
    if logos_lsp::program::normalize(from) == logos_lsp::program::normalize(to) {
        return Vec::new();
    }
    let mut not_copied = Vec::new();
    for name in files_named(info) {
        let relative = Path::new(&name);
        let inside = relative.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        });
        if !inside {
            if !relative.is_absolute() {
                not_copied.push(format!("{name} (outside the model's folder)"));
            }
            continue;
        }
        let (source, target) = (from.join(relative), to.join(relative));
        let Ok(bytes) = std::fs::read(&source) else {
            continue;
        };
        match std::fs::read(&target) {
            Ok(there) if there == bytes => continue,
            Ok(_) => {
                not_copied.push(format!("{name} (another file has its name there)"));
                continue;
            }
            Err(_) => {}
        }
        let copied = target
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&target, &bytes));
        if let Err(e) = copied {
            not_copied.push(format!("{name} ({e})"));
        }
    }
    not_copied
}

/// The file a `file:` address in the Info text names, relative to the model's folder `dir`.
pub fn file_of(dir: &Path, src: &str) -> Result<PathBuf, String> {
    let path = src
        .trim()
        .strip_prefix("file:")
        .ok_or_else(|| format!("{src} isn't a file beside the model"))?;
    let path = dir.join(percent_decoded(path));
    if path.exists() {
        Ok(path)
    } else {
        Err(format!("there is no file {}", path.display()))
    }
}

/// A file name as a path in the Info text: everything but letters, digits and `-._~` written as
/// `%XX`, so spaces and parentheses don't end the Markdown address.
fn percent_encoded(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// `%20` and the other `%XX` escapes NetLogo's local paths use, decoded.
pub(crate) fn percent_decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(resources: &str) -> Nlogox {
        Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\">\
             <code><![CDATA[]]></code><widgets></widgets><info></info>{resources}</model>"
        ))
        .unwrap()
    }

    #[test]
    fn bundled_images_and_files_beside_the_model() {
        let m = model(
            "<resources><resource name=\"dot\" extension=\"png\">iVBO\n Rw==</resource>\
             <resource name=\"data\" extension=\"csv\">YSxi</resource></resources>",
        );
        let dir = tempfile::tempdir().unwrap();
        let dot = read(&m, dir.path(), "dot").unwrap();
        assert_eq!(dot.media_type, "image/png");
        assert_eq!(dot.bytes, [0x89, 0x50, 0x4e, 0x47]);
        assert_eq!(data_address(&dot), "data:image/png;base64,iVBORw==");
        assert!(
            read(&m, dir.path(), "data")
                .unwrap_err()
                .contains("isn't an image")
        );
        assert!(
            read(&m, dir.path(), "nothing")
                .unwrap_err()
                .contains("no bundled resource")
        );

        std::fs::write(dir.path().join("Dust Storm.mp4"), b"video").unwrap();
        let clip = read(&m, dir.path(), "file:Dust%20Storm.mp4").unwrap();
        assert_eq!(clip.media_type, "video/mp4");
        assert_eq!(clip.bytes, b"video");
        assert_eq!(shown(&clip).address, None);
        assert!(shown(&dot).address.unwrap().starts_with("data:image/png"));
        assert!(
            read(&m, dir.path(), "file:gone.png")
                .unwrap_err()
                .contains("no file")
        );
        assert!(read(&m, dir.path(), "https://example.org/a.png").is_err());
    }

    #[test]
    fn a_bare_relative_path_is_a_file_beside_the_model() {
        let m = model(
            "<resources><resource name=\"dot\" extension=\"png\">iVBORw==</resource></resources>",
        );
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("info")).unwrap();
        std::fs::write(dir.path().join("info/run.gif"), b"gif").unwrap();
        std::fs::write(dir.path().join("info/Big Map.png"), b"map").unwrap();
        std::fs::write(dir.path().join("dot"), b"not the resource").unwrap();
        // The same file by either spelling, and with %20 as NetLogo's paths have it.
        for src in ["info/run.gif", "file:info/run.gif", "./info/run.gif"] {
            let got = read(&m, dir.path(), src).unwrap();
            assert_eq!(
                (got.media_type, got.bytes.as_slice()),
                ("image/gif", &b"gif"[..]),
                "{src}"
            );
        }
        assert_eq!(
            read(&m, dir.path(), "info/Big%20Map.png").unwrap().bytes,
            b"map"
        );
        // A bundled resource of that name wins over a file of that name.
        assert_eq!(
            read(&m, dir.path(), "dot").unwrap().bytes,
            [0x89, 0x50, 0x4e, 0x47]
        );
        // What isn't there, or isn't a picture, says so.
        assert!(
            read(&m, dir.path(), "info/gone.png")
                .unwrap_err()
                .contains("no bundled resource")
        );
        std::fs::write(dir.path().join("info/a.txt"), b"text").unwrap();
        assert!(
            read(&m, dir.path(), "info/a.txt")
                .unwrap_err()
                .contains("isn't an image")
        );
    }

    #[test]
    fn a_path_cannot_leave_the_models_folder() {
        let m = model("");
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("model");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(root.path().join("secret.png"), b"secret").unwrap();
        let outside = root.path().join("secret.png");
        for src in [
            "../secret.png",
            "file:../secret.png",
            "info/../../secret.png",
            "%2E%2E/secret.png",
            outside.to_str().unwrap(),
            &format!("file:{}", outside.display()),
            "C:/Windows/Boot/x.png",
            r"\\server\share\x.png",
        ] {
            assert!(read(&m, &dir, src).is_err(), "{src}");
        }
        // The `..` forms are refused, not merely missing.
        assert!(
            read(&m, &dir, "../secret.png")
                .unwrap_err()
                .contains("isn't inside")
        );
        assert!(
            read(&m, &dir, "file:../secret.png")
                .unwrap_err()
                .contains("isn't inside")
        );
    }

    #[test]
    fn pasted_files_go_beside_the_model_and_are_named_relative_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let model_path = dir.path().join("Dust Bowl.nlogox");
        let first = save_pasted(&model_path, "Black Sunday (1935).png", b"one").unwrap();
        assert_eq!(
            first,
            "file:Dust%20Bowl%20files/Black%20Sunday%20%281935%29.png"
        );
        assert_eq!(
            std::fs::read(dir.path().join("Dust Bowl files/Black Sunday (1935).png")).unwrap(),
            b"one"
        );
        // The same file again is kept once; another with its name gets a number.
        assert_eq!(
            save_pasted(&model_path, "Black Sunday (1935).png", b"one").unwrap(),
            first
        );
        assert_eq!(
            save_pasted(&model_path, "Black Sunday (1935).png", b"two").unwrap(),
            "file:Dust%20Bowl%20files/Black%20Sunday%20%281935%29-2.png"
        );
        // A name can't leave the folder.
        assert_eq!(
            save_pasted(&model_path, "../notes.pdf", b"pdf").unwrap(),
            "file:Dust%20Bowl%20files/-notes.pdf"
        );
        // The Info tab reads and opens what it was given.
        let m = model("");
        assert_eq!(read(&m, dir.path(), &first).unwrap().bytes, b"one");
        assert!(file_of(dir.path(), "file:Dust%20Bowl%20files/-notes.pdf").is_ok());
        assert!(file_of(dir.path(), "notes.pdf").is_err());
    }

    #[test]
    fn a_video_title_names_a_file_the_info_text_carries() {
        let info = "![Dust storm, 1936](file:info/still-8s.png \"video:info/dust%20storm.mp4\")
                    ![b](file:b.png 'video:file:info/b.mp4') ![c](file:c.png \"video:https://e.org/c.mp4\") ![d](file:d.png \"a title\")";
        assert_eq!(
            files_named(info),
            [
                "info/still-8s.png",
                "b.png",
                "info/b.mp4",
                "c.png",
                "d.png",
                "info/dust storm.mp4"
            ]
        );
    }

    #[test]
    fn save_as_takes_the_video_named_by_a_title() {
        let root = tempfile::tempdir().unwrap();
        let (old_dir, new_dir) = (root.path().join("a"), root.path().join("b"));
        std::fs::create_dir_all(old_dir.join("info")).unwrap();
        std::fs::create_dir_all(&new_dir).unwrap();
        std::fs::write(old_dir.join("info/still.png"), b"png").unwrap();
        std::fs::write(old_dir.join("info/clip.mp4"), b"mp4").unwrap();
        let info = "![x](file:info/still.png \"video:info/clip.mp4\")";
        let left = follow_save_as(&old_dir.join("M.nlogox"), &new_dir.join("M.nlogox"), info);
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(
            std::fs::read(new_dir.join("info/clip.mp4")).unwrap(),
            b"mp4"
        );
        assert_eq!(
            std::fs::read(new_dir.join("info/still.png")).unwrap(),
            b"png"
        );
    }

    #[test]
    fn save_as_to_another_folder_takes_the_info_files_along() {
        let root = tempfile::tempdir().unwrap();
        let (old_dir, new_dir) = (root.path().join("a"), root.path().join("b"));
        std::fs::create_dir_all(&new_dir).unwrap();
        let old = old_dir.join("Dust Bowl.nlogox");
        let map = save_pasted(&old, "map.png", b"map").unwrap();
        std::fs::write(old_dir.join("notes.pdf"), b"notes").unwrap();
        std::fs::write(new_dir.join("taken.png"), b"mine").unwrap();
        std::fs::write(old_dir.join("taken.png"), b"theirs").unwrap();
        let info = format!(
            "![Map]({map}) and [notes](file:notes.pdf)\n<img src=\"file:taken.png\" width=\"50\">\n\
             ![Up](file:../up.png) ![Web](https://example.org/x.png) ![Gone](file:gone.png)"
        );
        assert_eq!(
            files_named(&info),
            [
                "Dust Bowl files/map.png",
                "notes.pdf",
                "taken.png",
                "../up.png",
                "gone.png"
            ]
        );
        let not_copied = follow_save_as(&old, &new_dir.join("Dust Bowl 2.nlogox"), &info);
        assert_eq!(
            std::fs::read(new_dir.join("Dust Bowl files/map.png")).unwrap(),
            b"map"
        );
        assert_eq!(std::fs::read(new_dir.join("notes.pdf")).unwrap(), b"notes");
        assert_eq!(std::fs::read(new_dir.join("taken.png")).unwrap(), b"mine");
        assert_eq!(
            not_copied,
            [
                "taken.png (another file has its name there)",
                "../up.png (outside the model's folder)"
            ]
        );
        // In the same folder there is nothing to copy.
        assert!(follow_save_as(&old, &old_dir.join("Other.nlogox"), &info).is_empty());
    }
}
