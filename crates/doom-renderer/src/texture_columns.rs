//! Wall texture columns as vanilla's `R_GetColumn` hands them to the column
//! drawers (`R_GenerateLookup` / `R_GenerateComposite` in `r_data.c`).
//!
//! Vanilla does not compose every texture into an image. A column covered by
//! exactly one patch is read straight out of that patch lump, starting at the
//! pixels of its first post: the texture's `originy` is ignored and the bytes
//! after a short post (the next post's header, the next column) are read as
//! pixels. Only columns covered by two or more patches are composed, into one
//! buffer per texture where each column is `height` bytes followed by the
//! next column. `R_DrawColumn` then indexes the column with `& 127`, so a
//! texture shorter than 128 rows shows whatever follows it ("tutti-frutti").
//!
//! [`VanillaColumns::reads`] keeps, for every column, the 128 bytes those
//! reads can reach, so walls draw exactly what vanilla draws. Masked middle
//! textures go through `R_DrawMaskedColumn` instead, which walks the posts of
//! a single-patch column ([`VanillaColumns::posts`]).

use crate::prelude::*;

/// Bytes `R_DrawColumn` can read from a column pointer (`& 127`).
pub const COLUMN_READ: usize = 128;

/// One run of opaque pixels in a masked column (a patch `post_t`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Post {
    /// First row of the run (`topdelta`).
    pub topdelta: i32,
    /// Rows in the run.
    pub length: i32,
    /// Offset of the run's pixels in [`VanillaColumns::post_data`], where
    /// [`COLUMN_READ`] bytes are kept for it: the run's pixels and whatever
    /// follows them, which `R_DrawMaskedColumn` reads past a short run.
    pub data: u32,
}

/// A texture's columns as vanilla reads them.
#[derive(Clone, Debug, Default)]
pub struct VanillaColumns {
    /// `width * COLUMN_READ` bytes: what `R_DrawColumn` reads per column.
    pub reads: Vec<u8>,
    /// Per column: the range of [`Self::post_list`] holding its posts.
    pub posts: Vec<(u32, u32)>,
    /// All posts, column by column.
    pub post_list: Vec<Post>,
    /// Pixels of all posts.
    pub post_data: Vec<u8>,
}

/// A patch placed in a texture (`texpatch_t`).
#[derive(Clone, Copy, Debug)]
pub struct PlacedPatch<'a> {
    /// `originx`.
    pub origin_x: i32,
    /// `originy`.
    pub origin_y: i32,
    /// The patch lump, or `None` when it is missing from the WAD.
    pub lump: Option<&'a [u8]>,
}

fn u16_at(data: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes([
        *data.get(at)?,
        *data.get(at + 1)?,
    ])))
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    let b = data.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// `patch->columnofs[col]`, the offset of a patch column's first post.
fn column_offset(lump: &[u8], col: usize) -> Option<usize> {
    u32_at(lump, 8 + col * 4)
}

/// The [`COLUMN_READ`] bytes from `from` on, zero past the end of `src`
/// (where vanilla would read whatever memory follows the lump).
pub(crate) fn readable_from(src: &[u8], from: usize) -> [u8; COLUMN_READ] {
    let mut out = [0u8; COLUMN_READ];
    let from = from.min(src.len());
    let bytes = &src[from..(from + COLUMN_READ).min(src.len())];
    out[..bytes.len()].copy_from_slice(bytes);
    out
}

/// Walk the posts of the patch column at `offset` (`topdelta 0xff` ends it),
/// passing each post's `topdelta`, pixels and the lump offset of its pixels.
pub(crate) fn for_each_post(lump: &[u8], mut offset: usize, mut f: impl FnMut(i32, &[u8], usize)) {
    while let Some(&topdelta) = lump.get(offset) {
        if topdelta == 0xFF {
            break;
        }
        let Some(&length) = lump.get(offset + 1) else {
            break;
        };
        let start = offset + 3;
        let end = (start + usize::from(length)).min(lump.len());
        f(
            i32::from(topdelta),
            lump.get(start..end).unwrap_or(&[]),
            start,
        );
        offset += usize::from(length) + 4;
    }
}

impl VanillaColumns {
    /// Build the columns of a `width` x `height` texture made of `patches`.
    #[must_use]
    pub fn build(width: usize, height: usize, patches: &[PlacedPatch<'_>]) -> Self {
        // R_GenerateLookup: which patch (and patch column) covers each column.
        let mut patchcount = vec![0u32; width];
        let mut single: Vec<Option<(&[u8], usize)>> = vec![None; width];
        for p in patches {
            let Some(lump) = p.lump else { continue };
            let Some(pw) = u16_at(lump, 0) else { continue };
            let x1 = p.origin_x;
            let x2 = (x1 + pw as i32).min(width as i32);
            for x in x1.max(0)..x2 {
                let x = x as usize;
                patchcount[x] += 1;
                single[x] = column_offset(lump, (x as i32 - x1) as usize).map(|ofs| (lump, ofs));
            }
        }

        // Columns with two or more patches (or none) are composed into one
        // buffer, `height` bytes each, in column order.
        let mut composite_ofs = vec![usize::MAX; width];
        let mut composite_size = 0;
        for x in 0..width {
            if patchcount[x] != 1 {
                composite_ofs[x] = composite_size;
                composite_size += height;
            }
        }
        let mut composite = vec![0u8; composite_size];
        for p in patches {
            let Some(lump) = p.lump else { continue };
            let Some(pw) = u16_at(lump, 0) else { continue };
            let x1 = p.origin_x;
            let x2 = (x1 + pw as i32).min(width as i32);
            for x in x1.max(0)..x2 {
                let base = composite_ofs[x as usize];
                if base == usize::MAX {
                    continue;
                }
                let Some(ofs) = column_offset(lump, (x - x1) as usize) else {
                    continue;
                };
                // R_DrawColumnInCache.
                for_each_post(lump, ofs, |topdelta, pixels, _| {
                    let mut count = pixels.len() as i32;
                    let mut position = p.origin_y + topdelta;
                    // Vanilla clips a post that starts above the texture
                    // but still copies from the post's first pixel: the
                    // rows above are dropped from the bottom, not the top
                    // (TEKWALL1's upper patch shows its own top rows).
                    if position < 0 {
                        count += position;
                        position = 0;
                    }
                    if position + count > height as i32 {
                        count = height as i32 - position;
                    }
                    if count > 0 {
                        let dst = base + position as usize;
                        composite[dst..dst + count as usize]
                            .copy_from_slice(&pixels[..count as usize]);
                    }
                });
            }
        }

        let mut out = Self {
            reads: vec![0u8; width * COLUMN_READ],
            posts: Vec::with_capacity(width),
            post_list: Vec::new(),
            post_data: Vec::new(),
        };
        for x in 0..width {
            let first_post = out.post_list.len() as u32;
            let read = if let (1, Some((lump, ofs))) = (patchcount[x], single[x]) {
                for_each_post(lump, ofs, |topdelta, pixels, at| {
                    out.post_list.push(Post {
                        topdelta,
                        length: pixels.len() as i32,
                        data: out.post_data.len() as u32,
                    });
                    out.post_data.extend_from_slice(&readable_from(lump, at));
                });
                // The pixels of the first post and whatever follows them.
                readable_from(lump, ofs + 3)
            } else {
                let read = readable_from(&composite, composite_ofs[x]);
                // A composed column is drawn as one solid run (vanilla would
                // misread the composed bytes as post headers).
                out.post_list.push(Post {
                    topdelta: 0,
                    length: height as i32,
                    data: out.post_data.len() as u32,
                });
                out.post_data.extend_from_slice(&read);
                read
            };
            out.reads[x * COLUMN_READ..(x + 1) * COLUMN_READ].copy_from_slice(&read);
            out.posts
                .push((first_post, out.post_list.len() as u32 - first_post));
        }
        out
    }

    /// The 128 readable bytes of column `x`.
    #[inline]
    #[must_use]
    pub fn read(&self, x: usize) -> &[u8] {
        &self.reads[x * COLUMN_READ..(x + 1) * COLUMN_READ]
    }

    /// The posts of column `x` and the pixel data they index.
    #[inline]
    #[must_use]
    pub fn column_posts(&self, x: usize) -> &[Post] {
        let (first, count) = self.posts[x];
        &self.post_list[first as usize..(first + count) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A patch whose columns each hold the given posts `(topdelta, pixels)`.
    fn patch(columns: &[&[(u8, &[u8])]]) -> Vec<u8> {
        let w = columns.len();
        let mut out = Vec::new();
        out.extend_from_slice(&(w as u16).to_le_bytes());
        out.extend_from_slice(&64u16.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        let table = out.len();
        out.resize(table + 4 * w, 0);
        for (c, posts) in columns.iter().enumerate() {
            let ofs = out.len() as u32;
            out[table + 4 * c..table + 4 * c + 4].copy_from_slice(&ofs.to_le_bytes());
            for (top, px) in *posts {
                out.push(*top);
                out.push(px.len() as u8);
                out.push(0xAA);
                out.extend_from_slice(px);
                out.push(0xBB);
            }
            out.push(0xFF);
        }
        out
    }

    #[test]
    fn single_patch_column_ignores_origin_y_and_reads_on() {
        let lump = patch(&[&[(0, &[1, 2, 3])], &[(0, &[4, 5])]]);
        let cols = VanillaColumns::build(
            2,
            8,
            &[PlacedPatch {
                origin_x: 0,
                origin_y: 5,
                lump: Some(&lump),
            }],
        );
        // Pixels from row 0, then the trailing pad and end marker, then the
        // next column's post header.
        assert_eq!(&cols.read(0)[..7], &[1, 2, 3, 0xBB, 0xFF, 0, 2]);
        assert_eq!(
            cols.column_posts(0),
            &[Post {
                topdelta: 0,
                length: 3,
                data: 0
            }]
        );
        assert_eq!(&cols.post_data[..3], &[1, 2, 3]);
    }

    #[test]
    fn overlapping_patches_compose_with_origin_y() {
        let a = patch(&[&[(0, &[1, 1, 1, 1])]]);
        let b = patch(&[&[(0, &[2, 2])]]);
        let cols = VanillaColumns::build(
            1,
            4,
            &[
                PlacedPatch {
                    origin_x: 0,
                    origin_y: 0,
                    lump: Some(&a),
                },
                PlacedPatch {
                    origin_x: 0,
                    origin_y: 1,
                    lump: Some(&b),
                },
            ],
        );
        assert_eq!(&cols.read(0)[..4], &[1, 2, 2, 1]);
        // Past the composite: zero.
        assert_eq!(cols.read(0)[4], 0);
        assert_eq!(cols.column_posts(0)[0].length, 4);
    }

    #[test]
    fn composite_columns_run_into_the_next_one() {
        let a = patch(&[&[(0, &[1, 1])], &[(0, &[3, 3])]]);
        let cols = VanillaColumns::build(
            2,
            2,
            &[
                PlacedPatch {
                    origin_x: 0,
                    origin_y: 0,
                    lump: Some(&a),
                },
                PlacedPatch {
                    origin_x: 0,
                    origin_y: 0,
                    lump: Some(&a),
                },
            ],
        );
        assert_eq!(&cols.read(0)[..4], &[1, 1, 3, 3]);
        assert_eq!(&cols.read(1)[..3], &[3, 3, 0]);
    }

    #[test]
    fn negative_origin_y_drops_the_bottom_rows() {
        // Vanilla's `R_DrawColumnInCache` shortens a post that starts above
        // the texture but still copies from its first pixel.
        let a = patch(&[&[(0, &[7, 8, 9])]]);
        let cols = VanillaColumns::build(
            1,
            4,
            &[
                PlacedPatch {
                    origin_x: 0,
                    origin_y: -1,
                    lump: Some(&a),
                },
                PlacedPatch {
                    origin_x: 0,
                    origin_y: 3,
                    lump: Some(&a),
                },
            ],
        );
        assert_eq!(&cols.read(0)[..4], &[7, 8, 0, 7]);
    }

    #[test]
    fn masked_posts_keep_gaps() {
        let lump = patch(&[&[(2, &[5, 6]), (10, &[7])]]);
        let cols = VanillaColumns::build(
            1,
            16,
            &[PlacedPatch {
                origin_x: 0,
                origin_y: 0,
                lump: Some(&lump),
            }],
        );
        let posts = cols.column_posts(0);
        assert_eq!(posts.len(), 2);
        assert_eq!((posts[0].topdelta, posts[0].length), (2, 2));
        assert_eq!((posts[1].topdelta, posts[1].length), (10, 1));
        assert_eq!(cols.post_data[posts[1].data as usize], 7);
    }

    #[test]
    fn missing_patch_leaves_a_zero_column() {
        let cols = VanillaColumns::build(
            1,
            8,
            &[PlacedPatch {
                origin_x: 0,
                origin_y: 0,
                lump: None,
            }],
        );
        assert!(cols.read(0).iter().all(|&b| b == 0));
    }
}
