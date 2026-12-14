//! `r_bsp.c`: BSP traversal, solid-wall clipping and line culling.

use super::math::{ANG90, ANG180, point_on_side};
use super::{ClipRange, Frame, NF_SUBSECTOR, SegInfo, is_sky};
use doom_types::trig::ANGLETOFINESHIFT;

const BOXTOP: usize = 0;
const BOXBOTTOM: usize = 1;
const BOXLEFT: usize = 2;
const BOXRIGHT: usize = 3;

/// `checkcoord[12][4]`: the box corners that bound its silhouette, by where
/// the viewer is relative to the box.
const CHECKCOORD: [[usize; 4]; 12] = [
    [3, 0, 2, 1],
    [3, 0, 2, 0],
    [3, 1, 2, 0],
    [0, 0, 0, 0],
    [2, 0, 2, 1],
    [0, 0, 0, 0],
    [3, 1, 3, 0],
    [0, 0, 0, 0],
    [2, 0, 3, 1],
    [2, 1, 3, 1],
    [2, 1, 3, 0],
    [0, 0, 0, 0],
];

impl Frame<'_, '_> {
    /// `R_ClipSolidWallSegment`: draw the visible parts of `first..=last`
    /// and mark the range solid.
    fn clip_solid_wall_segment(&mut self, seg: &SegInfo, first: i32, last: i32) {
        // Find the first range that touches the range (adjacent pixels are
        // touching).
        let mut start = 0;
        while self.st.solidsegs[start].last < first - 1 {
            start += 1;
        }

        if first < self.st.solidsegs[start].first {
            if last < self.st.solidsegs[start].first - 1 {
                // Post is entirely visible (above start), so insert a new
                // clippost.
                self.store_wall_range(seg, first, last);
                self.st.solidsegs.insert(start, ClipRange { first, last });
                return;
            }
            // There is a fragment above *start.
            let end = self.st.solidsegs[start].first - 1;
            self.store_wall_range(seg, first, end);
            // Now adjust the clip size.
            self.st.solidsegs[start].first = first;
        }

        // Bottom contained in start?
        if last <= self.st.solidsegs[start].last {
            return;
        }

        let mut next = start;
        while last >= self.st.solidsegs[next + 1].first - 1 {
            // There is a fragment between two posts.
            let from = self.st.solidsegs[next].last + 1;
            let to = self.st.solidsegs[next + 1].first - 1;
            self.store_wall_range(seg, from, to);
            next += 1;
            if last <= self.st.solidsegs[next].last {
                // Bottom is contained in next. Adjust the clip size.
                self.st.solidsegs[start].last = self.st.solidsegs[next].last;
                self.crunch(start, next);
                return;
            }
        }

        // There is a fragment after *next.
        let from = self.st.solidsegs[next].last + 1;
        self.store_wall_range(seg, from, last);
        // Adjust the clip size.
        self.st.solidsegs[start].last = last;
        self.crunch(start, next);
    }

    /// Remove the clipposts between `start` and `next` (the `crunch:` label).
    fn crunch(&mut self, start: usize, next: usize) {
        if next != start {
            self.st.solidsegs.drain(start + 1..=next);
        }
    }

    /// `R_ClipPassWallSegment`: draw the visible parts of a see-through
    /// wall without marking anything solid.
    fn clip_pass_wall_segment(&mut self, seg: &SegInfo, first: i32, last: i32) {
        let mut start = 0;
        while self.st.solidsegs[start].last < first - 1 {
            start += 1;
        }

        if first < self.st.solidsegs[start].first {
            if last < self.st.solidsegs[start].first - 1 {
                // Post is entirely visible (above start).
                self.store_wall_range(seg, first, last);
                return;
            }
            // There is a fragment above *start.
            let end = self.st.solidsegs[start].first - 1;
            self.store_wall_range(seg, first, end);
        }

        // Bottom contained in start?
        if last <= self.st.solidsegs[start].last {
            return;
        }

        while last >= self.st.solidsegs[start + 1].first - 1 {
            // There is a fragment between two posts.
            let from = self.st.solidsegs[start].last + 1;
            let to = self.st.solidsegs[start + 1].first - 1;
            self.store_wall_range(seg, from, to);
            start += 1;
            if last <= self.st.solidsegs[start].last {
                return;
            }
        }

        // There is a fragment after *next.
        let from = self.st.solidsegs[start].last + 1;
        self.store_wall_range(seg, from, last);
    }

    /// `R_AddLine`: cull a seg against the view and clip it into the
    /// solid-seg list.
    fn add_line(&mut self, seg_idx: usize) {
        let Some(seg) = self.seg_info(seg_idx) else {
            return;
        };
        // OPTIMIZE: quickly reject orthogonal back sides.
        let mut angle1 = self.point_to_angle(seg.v1x, seg.v1y);
        let mut angle2 = self.point_to_angle(seg.v2x, seg.v2y);

        // Clip to view edges.
        let span = angle1.wrapping_sub(angle2);

        // Back side? I.e. backface culling?
        if span >= ANG180 {
            return;
        }

        // Global angle needed by segcalc.
        let rw_angle1 = angle1;
        angle1 = angle1.wrapping_sub(self.viewangle);
        angle2 = angle2.wrapping_sub(self.viewangle);

        let clipangle = self.t.clipangle;
        let mut tspan = angle1.wrapping_add(clipangle);
        if tspan > 2 * clipangle {
            tspan -= 2 * clipangle;
            // Totally off the left edge?
            if tspan >= span {
                return;
            }
            angle1 = clipangle;
        }
        tspan = clipangle.wrapping_sub(angle2);
        if tspan > 2 * clipangle {
            tspan -= 2 * clipangle;
            // Totally off the left edge?
            if tspan >= span {
                return;
            }
            angle2 = clipangle.wrapping_neg();
        }

        // The seg is in the view range, but not necessarily visible.
        let angle1 = (angle1.wrapping_add(ANG90) >> ANGLETOFINESHIFT) as usize;
        let angle2 = (angle2.wrapping_add(ANG90) >> ANGLETOFINESHIFT) as usize;
        let x1 = self.t.viewangletox[angle1];
        let x2 = self.t.viewangletox[angle2];

        // Does not cross a pixel?
        if x1 == x2 {
            return;
        }

        self.rw_angle1 = rw_angle1;
        let level = self.level();
        let front = &level.sectors[self.frontsector];

        let Some(back_idx) = seg.back else {
            // Single sided line?
            self.clip_solid_wall_segment(&seg, x1, x2 - 1);
            return;
        };
        let back = &level.sectors[back_idx];

        // Closed door.
        if back.ceil_height.0 <= front.floor_height.0 || back.floor_height.0 >= front.ceil_height.0
        {
            self.clip_solid_wall_segment(&seg, x1, x2 - 1);
            return;
        }

        // Window.
        if back.ceil_height.0 != front.ceil_height.0 || back.floor_height.0 != front.floor_height.0
        {
            self.clip_pass_wall_segment(&seg, x1, x2 - 1);
            return;
        }

        // Reject empty lines used for triggers and special events.
        // Identical floor and ceiling on both sides, identical light levels
        // on both sides, and no middle texture.
        let mid = level.sidedefs[seg.sidedef].middle_texture;
        if same_pic(back.ceil_flat, front.ceil_flat)
            && same_pic(back.floor_flat, front.floor_flat)
            && back.light_level == front.light_level
            && self.texture(mid).is_none()
        {
            return;
        }

        self.clip_pass_wall_segment(&seg, x1, x2 - 1);
    }

    /// `R_CheckBBox`: whether any part of a node's bounding box (`top`,
    /// `bottom`, `left`, `right` in 16.16) might be visible.
    fn check_bbox(&self, bspcoord: [i32; 4]) -> bool {
        // Find the corners of the box that define the edges from current
        // viewpoint.
        let boxx = if self.viewx <= bspcoord[BOXLEFT] {
            0
        } else if self.viewx < bspcoord[BOXRIGHT] {
            1
        } else {
            2
        };
        let boxy = if self.viewy >= bspcoord[BOXTOP] {
            0
        } else if self.viewy > bspcoord[BOXBOTTOM] {
            1
        } else {
            2
        };
        let boxpos = (boxy << 2) + boxx;
        if boxpos == 5 {
            return true;
        }

        let c = CHECKCOORD[boxpos];
        let (x1, y1, x2, y2) = (
            bspcoord[c[0]],
            bspcoord[c[1]],
            bspcoord[c[2]],
            bspcoord[c[3]],
        );

        // Check clip list for an open space.
        let mut angle1 = self.point_to_angle(x1, y1).wrapping_sub(self.viewangle);
        let mut angle2 = self.point_to_angle(x2, y2).wrapping_sub(self.viewangle);
        let span = angle1.wrapping_sub(angle2);

        // Sitting on a line?
        if span >= ANG180 {
            return true;
        }

        let clipangle = self.t.clipangle;
        let mut tspan = angle1.wrapping_add(clipangle);
        if tspan > 2 * clipangle {
            tspan -= 2 * clipangle;
            // Totally off the left edge?
            if tspan >= span {
                return false;
            }
            angle1 = clipangle;
        }
        tspan = clipangle.wrapping_sub(angle2);
        if tspan > 2 * clipangle {
            tspan -= 2 * clipangle;
            // Totally off the left edge?
            if tspan >= span {
                return false;
            }
            angle2 = clipangle.wrapping_neg();
        }

        // Find the first clippost that touches the source post (adjacent
        // pixels are touching).
        let angle1 = (angle1.wrapping_add(ANG90) >> ANGLETOFINESHIFT) as usize;
        let angle2 = (angle2.wrapping_add(ANG90) >> ANGLETOFINESHIFT) as usize;
        let sx1 = self.t.viewangletox[angle1];
        let mut sx2 = self.t.viewangletox[angle2];

        // Does not cross a pixel.
        if sx1 == sx2 {
            return false;
        }
        sx2 -= 1;

        let mut start = 0;
        while self.st.solidsegs[start].last < sx2 {
            start += 1;
        }
        // The clippost contains the new span.
        !(sx1 >= self.st.solidsegs[start].first && sx2 <= self.st.solidsegs[start].last)
    }

    /// `R_Subsector`: add a subsector's sprites and segs.
    pub(super) fn subsector(&mut self, num: usize) {
        let level = self.level();
        let Some(sub) = level.ssectors.get(num) else {
            return;
        };
        let Some(sector_idx) = super::subsector_sector(level, num) else {
            return;
        };
        let sector = &level.sectors[sector_idx];
        let light = i32::from(sector.light_level);
        self.frontsector = sector_idx;

        self.st.floorplane = if sector.floor_height.0 < self.viewz {
            Some(self.find_plane(sector.floor_height.0, sector.floor_flat, light))
        } else {
            None
        };
        self.st.ceilingplane = if sector.ceil_height.0 > self.viewz || is_sky(sector.ceil_flat) {
            Some(self.find_plane(sector.ceil_height.0, sector.ceil_flat, light))
        } else {
            None
        };

        self.add_sprites(sector_idx);

        let first = usize::from(sub.first_seg);
        for seg in first..first + usize::from(sub.seg_count) {
            self.add_line(seg);
        }
    }

    /// `R_RenderBSPNode`: walk the tree front to back, skipping back sides
    /// whose bounding box is hidden.
    pub(super) fn render_bsp_node(&mut self, mut bspnum: u16) {
        // Recursion on the back side, a loop on the front side.
        loop {
            if bspnum & NF_SUBSECTOR != 0 {
                if bspnum == 0xFFFF {
                    self.subsector(0);
                } else {
                    self.subsector(usize::from(bspnum & !NF_SUBSECTOR));
                }
                return;
            }
            let level = self.level();
            let Some(node) = level.nodes.get(usize::from(bspnum)) else {
                return;
            };
            // Decide which side the view point is on.
            let side = point_on_side(
                self.viewx,
                self.viewy,
                i32::from(node.x) << 16,
                i32::from(node.y) << 16,
                i32::from(node.dx) << 16,
                i32::from(node.dy) << 16,
            );
            let (front, back, back_box) = if side {
                (node.left_child, node.right_child, node.right_bbox)
            } else {
                (node.right_child, node.left_child, node.left_bbox)
            };
            // Recursively divide front space.
            self.render_bsp_node(front);
            // Possibly divide back space.
            let bbox = [
                i32::from(back_box.ymax) << 16,
                i32::from(back_box.ymin) << 16,
                i32::from(back_box.xmin) << 16,
                i32::from(back_box.xmax) << 16,
            ];
            if !self.check_bbox(bbox) {
                return;
            }
            bspnum = back;
        }
    }
}

/// Flat names compare as vanilla's flat numbers do (case-insensitive,
/// padding ignored).
pub(super) fn same_pic(a: [u8; 8], b: [u8; 8]) -> bool {
    let norm = |c: u8| if c == b' ' { 0 } else { c.to_ascii_uppercase() };
    a.iter().zip(&b).all(|(&x, &y)| norm(x) == norm(y))
}
