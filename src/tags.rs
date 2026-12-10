//! Reading and writing the tags of a music file, for the tag editor.
use std::path::Path;

use lofty::config::WriteOptions;
use lofty::picture::{Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag};

/// The fields the editor offers, in this order.
pub const FIELDS: [&str; 6] = ["Title", "Artist", "Album", "Year", "Genre", "Track"];
/// The longest text a field takes.
pub const MAX_LEN: usize = 200;
/// The largest cover picture that is put into a file.
pub const MAX_COVER: u64 = 10 << 20;

const KEYS: [ItemKey; 6] = [
    ItemKey::TrackTitle,
    ItemKey::TrackArtist,
    ItemKey::AlbumTitle,
    ItemKey::RecordingDate,
    ItemKey::Genre,
    ItemKey::TrackNumber,
];

/// What to do with the cover picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Cover {
    #[default]
    Keep,
    /// the bytes of a JPEG or PNG file
    Set(Vec<u8>),
    Remove,
}

/// Files whose tags can be written.
pub fn can_edit(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    const KINDS: [&str; 12] = [
        "mp3", "flac", "ogg", "oga", "opus", "m4a", "m4b", "mp4", "wav", "aif", "aiff", "ape",
    ];
    KINDS.contains(&ext.as_str()) && path.is_file()
}

/// Only digits may go into these fields.
pub fn digits_only(field: usize) -> bool {
    field == 3 || field == 5
}

/// The six fields as the file has them.
pub fn read(path: &Path) -> Result<[String; 6], String> {
    let file = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let mut out: [String; 6] = Default::default();
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Ok(out);
    };
    for (k, key) in KEYS.iter().enumerate() {
        out[k] = tag.get_string(*key).unwrap_or("").trim().to_string();
    }
    if out[3].is_empty() {
        out[3] = tag.get_string(ItemKey::Year).unwrap_or("").trim().to_string();
    }
    // "2004-05-01" and "7/12": the editor shows the year and the number alone
    out[3] = out[3].chars().take_while(char::is_ascii_digit).collect();
    out[5] = out[5].chars().take_while(char::is_ascii_digit).collect();
    Ok(out)
}

/// Writes the six fields (an empty one is removed) and the cover picture.
pub fn write(path: &Path, fields: &[String; 6], cover: &Cover) -> Result<(), String> {
    let mut file = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    if file.primary_tag().is_none() {
        let kind = file.primary_tag_type();
        file.insert_tag(Tag::new(kind));
    }
    let tag = file.primary_tag_mut().ok_or("this file takes no tags")?;
    for (k, key) in KEYS.iter().enumerate() {
        let text: String = fields[k].trim().chars().take(MAX_LEN).collect();
        if k == 3 {
            tag.remove_key(ItemKey::Year);
        }
        if text.is_empty() {
            tag.remove_key(*key);
        } else if !tag.insert_text(*key, text) {
            return Err(format!("this file cannot hold \"{}\"", FIELDS[k]));
        }
    }
    match cover {
        Cover::Keep => {}
        Cover::Remove => tag.remove_picture_type(PictureType::CoverFront),
        Cover::Set(bytes) => {
            let mut pic = Picture::from_reader(&mut &bytes[..]).map_err(|e| e.to_string())?;
            pic.set_pic_type(PictureType::CoverFront);
            tag.remove_picture_type(PictureType::CoverFront);
            tag.push_picture(pic);
        }
    }
    file.save_to_path(path, WriteOptions::default())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV file of silence: the smallest file that takes tags.
    fn wav(path: &Path) {
        let data = vec![0u8; 8000];
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(8000u32.to_le_bytes());
        b.extend(8000u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(8u16.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn tags_are_written_and_read_back() {
        let dir = std::env::temp_dir().join(format!("snazzamp-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.wav");
        wav(&path);
        assert!(can_edit(&path));
        assert_eq!(read(&path).unwrap(), <[String; 6]>::default());
        let f = ["Song", "Someone", "Record", "1999", "Jazz", "7"].map(String::from);
        write(&path, &f, &Cover::Keep).unwrap();
        assert_eq!(read(&path).unwrap(), f);
        // an emptied field is gone, the others stay
        let mut g = f.clone();
        g[2].clear();
        g[0] = "Other".into();
        write(&path, &g, &Cover::Keep).unwrap();
        assert_eq!(read(&path).unwrap(), g);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_music_files_are_offered() {
        assert!(!can_edit(Path::new("http://example.com/stream.mp3")));
        assert!(!can_edit(Path::new("song.mid")));
        assert!(digits_only(3) && digits_only(5) && !digits_only(0));
    }
}
