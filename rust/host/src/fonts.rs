//! Generate IBF1 or four-shade IBF2 bitmap fonts consumed by the firmware.
use anyhow::{Context, Result, ensure};
use clap::Args;
use freetype::{Library, RenderMode, face::LoadFlag, ffi};
use rusqlite::{Connection, OpenFlags};
use std::{collections::BTreeSet, fs, path::PathBuf, ptr, slice};

const SIZES: [u32; 12] = [10, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64];

#[derive(Args)]
pub struct BuildFonts {
    directory: PathBuf,
    /// Keep two bits of ink coverage per pixel for Fast grayscale.
    #[arg(long)]
    four_shade: bool,
    #[arg(long)]
    font: PathBuf,
    #[arg(long)]
    collection: Option<PathBuf>,
    #[arg(long)]
    license: Option<PathBuf>,
}

fn variation(library: &Library, face: &mut freetype::Face, size: u32) -> Result<()> {
    let raw = face.raw_mut() as *mut _;
    let mut variation = ptr::null_mut();
    if unsafe { ffi::FT_Get_MM_Var(raw, &mut variation) } != 0 {
        return Ok(());
    }
    let axes = unsafe { slice::from_raw_parts((*variation).axis, (*variation).num_axis as usize) };
    let coordinates: Vec<_> = axes
        .iter()
        .map(|axis| {
            if axis.tag == u32::from_be_bytes(*b"wght") as ffi::FT_ULong {
                ((if size >= 16 { 550 } else { 600 }) * 65536).clamp(axis.minimum, axis.maximum)
            } else {
                axis.def
            }
        })
        .collect();
    let error = unsafe {
        ffi::FT_Set_Var_Design_Coordinates(raw, coordinates.len() as _, coordinates.as_ptr())
    };
    unsafe {
        ffi::FT_Done_MM_Var(library.raw(), variation);
    }
    ensure!(error == 0, "failed to set font variation");
    Ok(())
}

impl BuildFonts {
    pub fn run(&self) -> Result<()> {
        fs::create_dir_all(&self.directory)?;
        let library = Library::init()?;
        let mut face = library.new_face(&self.font, 0)?;
        let codepoints = self.codepoints(&face)?;
        for size in SIZES {
            variation(&library, &mut face, size)?;
            self.build_atlas(&face, size, &codepoints)?;
        }
        if let Some(license) = &self.license {
            fs::copy(license, self.directory.join("OFL.txt"))?;
        }
        Ok(())
    }

    fn codepoints(&self, face: &freetype::Face) -> Result<Vec<u32>> {
        let supported: BTreeSet<_> = face.chars().map(|(cp, _)| cp as u32).collect();
        let requested = if let Some(collection) = &self.collection {
            let database =
                Connection::open_with_flags(collection, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let mut requested: BTreeSet<_> = (32..127).chain([176, 215, 8594]).collect();
            let mut stmt = database.prepare("select flds from notes")?;
            for row in stmt.query_map([], |row| row.get::<_, String>(0))? {
                requested.extend(row?.chars().map(u32::from).filter(|cp| *cp >= 32));
            }
            let missing = requested.difference(&supported).count();
            if missing != 0 {
                println!(
                    "Font lacks {missing} requested codepoints; unsupported glyphs will use the renderer fallback."
                );
            }
            requested
        } else {
            supported.clone()
        };
        let codepoints: Vec<_> = requested.intersection(&supported).copied().collect();
        Ok(codepoints)
    }

    fn build_atlas(&self, face: &freetype::Face, size: u32, codepoints: &[u32]) -> Result<()> {
        face.set_pixel_sizes(0, size)?;
        let ascender = (face
            .size_metrics()
            .context("missing font size metrics")?
            .ascender
            + 32)
            / 64;
        let mut index = Vec::with_capacity(codepoints.len() * 16);
        let mut bitmaps = Vec::new();
        for &cp in codepoints {
            self.append_glyph(face, cp, ascender as i32, &mut index, &mut bitmaps)?;
        }
        let mut file = (if self.four_shade { b"IBF2" } else { b"IBF1" }).to_vec();
        file.extend(size.to_le_bytes());
        file.extend(u32::try_from(codepoints.len())?.to_le_bytes());
        file.extend(index);
        file.extend(bitmaps);
        let path = self.directory.join(format!("font-{size}.ibf"));
        fs::write(&path, &file)?;
        println!(
            "{} {}",
            path.file_name().unwrap().to_string_lossy(),
            file.len()
        );
        Ok(())
    }

    fn append_glyph(
        &self,
        face: &freetype::Face,
        cp: u32,
        ascender: i32,
        index: &mut Vec<u8>,
        bitmaps: &mut Vec<u8>,
    ) -> Result<()> {
        face.load_char(cp as usize, LoadFlag::DEFAULT)?;
        let glyph = face.glyph();
        let advance = (glyph.advance().x as f64 / 64.0).round_ties_even() as i32;
        glyph.render_glyph(RenderMode::Normal)?;
        let bitmap = glyph.bitmap();
        let bx = glyph.bitmap_left();
        let bitmap_top = ascender - glyph.bitmap_top();
        let top = bitmap_top.min(ascender);
        let left = bx.min(0);
        let width = (bx + bitmap.width()).max(advance) - left;
        let height = (bitmap_top + bitmap.rows()).max(ascender) - top;
        ensure!(
            (0..=255).contains(&width)
                && (0..=255).contains(&height)
                && (-128..=127).contains(&left)
                && (-128..=127).contains(&top),
            "unsupported glyph bounds: {cp}"
        );
        let advance = u16::try_from(advance)?;
        index.extend(cp.to_le_bytes());
        index.extend(u32::try_from(bitmaps.len())?.to_le_bytes());
        index.extend(advance.to_le_bytes());
        index.extend([
            width as u8,
            height as u8,
            left as i8 as u8,
            top as i8 as u8,
            0,
            0,
        ]);
        let image = self.pack_bitmap(bitmap, width, height, bx - left, bitmap_top - top);
        bitmaps.extend(image);
        Ok(())
    }

    fn pack_bitmap(
        &self,
        bitmap: freetype::Bitmap,
        width: i32,
        height: i32,
        x_offset: i32,
        y_offset: i32,
    ) -> Vec<u8> {
        let row_bytes = (width as usize).div_ceil(if self.four_shade { 4 } else { 8 });
        let mut image = vec![if self.four_shade { 0 } else { 255 }; row_bytes * height as usize];
        let pitch = bitmap.pitch().unsigned_abs() as usize;
        for y in 0..bitmap.rows() as usize {
            let row = if bitmap.pitch() < 0 {
                bitmap.rows() as usize - y - 1
            } else {
                y
            };
            for x in 0..bitmap.width() as usize {
                let coverage = bitmap.buffer()[row * pitch + x];
                let x = x + x_offset as usize;
                let y = y + y_offset as usize;
                if self.four_shade {
                    // Same low-pair-first order as the game shade source.
                    let ink = ((u16::from(coverage) + 42) / 85) as u8;
                    image[y * row_bytes + x / 4] |= ink << (2 * (x % 4));
                } else if coverage >= 128 {
                    image[y * row_bytes + x / 8] &= !(0x80 >> (x % 8));
                }
            }
        }
        // IBF1 preserves the original zero padding of each packed row.
        if !self.four_shade && width % 8 != 0 {
            for row in image.chunks_exact_mut(row_bytes) {
                row[row_bytes - 1] &= 0xff << (8 - width % 8);
            }
        }
        image
    }
}
