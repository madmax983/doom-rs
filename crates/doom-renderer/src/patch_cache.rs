//! Cache for Doom picture-format patches loaded from the WAD.
//!
//! Patches are stored by uppercase lump name and parsed lazily on first access.
//! Used by the menu renderer and status bar to draw WAD graphics.

use hashbrown::HashMap;

use doom_wad::lump::LumpName;

use doom_wad::WadStack;

use crate::texture_compose::{PatchImage, parse_patch};

/// Lazy-loading cache for picture-format patches.
pub struct PatchCache {
    patches: HashMap<LumpName, PatchImage>,
}

impl PatchCache {
    /// Create an empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self {
            patches: HashMap::new(),
        }
    }

    /// Retrieves a patch graphic by lump name, dynamically loading and caching it from the active WAD file on first request.
    ///
    /// Returns `None` if the lump doesn't exist or isn't a valid patch.
    ///
    /// ⚡ Bolt Optimization:
    /// Avoids an extra `.clone()` on the string key and eliminates double hash lookups
    /// by using the `Entry` API during the cache miss path.
    pub fn get(&mut self, name: &str, wad: &WadStack) -> Option<&PatchImage> {
        let key = LumpName::from_str(name);
        let entry = self.patches.entry(key);
        match entry {
            hashbrown::hash_map::Entry::Occupied(o) => Some(o.into_mut()),
            hashbrown::hash_map::Entry::Vacant(v) => {
                let data = wad.lump_data(name)?;
                let patch = parse_patch(data)?;
                Some(v.insert(patch))
            }
        }
    }

    /// Returns an already-loaded patch without touching the WAD.
    ///
    /// Takes `&self`, so several cached patches can be borrowed at once (the
    /// finale's two-patch bunny scroll) after [`Self::get`] has loaded them.
    #[must_use]
    pub fn peek(&self, name: &str) -> Option<&PatchImage> {
        self.patches.get(&LumpName::from_str(name))
    }

    /// Preload all menu patches so first frame has no stutter.
    ///
    /// Missing lumps are silently skipped (e.g. Doom 2 has no episode patches).
    pub fn preload_menu_patches(&mut self, wad: &WadStack) {
        let names = [
            "M_DOOM", "M_NEWG", "M_NGAME", "M_OPTION", "M_OPTTTL", "M_LOADG", "M_SAVEG", "M_QUITG",
            "M_EPISOD", "M_EPI1", "M_EPI2", "M_EPI3", "M_EPI4", "M_JKILL", "M_ROUGH", "M_HURT",
            "M_ULTRA", "M_NMARE", "M_SKULL1", "M_SKULL2", "M_MESSG", "M_DETAIL", "M_SCRNSZ",
            "M_MSENS", "M_SVOL", "M_THERML", "M_THERMM", "M_THERMR", "M_THERMO", "M_PAUSE",
            "TITLEPIC", "CREDIT", "HELP", "HELP1", "HELP2", "M_RDTHIS", "M_LSLEFT", "M_LSCNTR",
            "M_LSRGHT",
        ];
        for name in &names {
            self.get(name, wad);
        }
    }

    /// Preload all status bar patches.
    pub fn preload_statusbar_patches(&mut self, wad: &WadStack) {
        // Tall red digits for ammo/health/armor.
        for i in 0..=9 {
            self.get(
                [
                    "STTNUM0", "STTNUM1", "STTNUM2", "STTNUM3", "STTNUM4", "STTNUM5", "STTNUM6",
                    "STTNUM7", "STTNUM8", "STTNUM9",
                ][i as usize],
                wad,
            );
        }
        self.get("STTMINUS", wad);
        self.get("STTPRCNT", wad);

        // Short yellow digits for ammo tally.
        for i in 0..=9 {
            self.get(
                [
                    "STYSNUM0", "STYSNUM1", "STYSNUM2", "STYSNUM3", "STYSNUM4", "STYSNUM5",
                    "STYSNUM6", "STYSNUM7", "STYSNUM8", "STYSNUM9",
                ][i as usize],
                wad,
            );
        }

        // Arms / weapon numbers.
        self.get("STARMS", wad);
        for i in 2..=7 {
            self.get(
                [
                    "STGNUM0", "STGNUM1", "STGNUM2", "STGNUM3", "STGNUM4", "STGNUM5", "STGNUM6",
                    "STGNUM7", "STGNUM8", "STGNUM9",
                ][i as usize],
                wad,
            );
        }

        // Keys.
        for i in 0..=5 {
            self.get(
                [
                    "STKEYS0", "STKEYS1", "STKEYS2", "STKEYS3", "STKEYS4", "STKEYS5",
                ][i as usize],
                wad,
            );
        }

        // Face backgrounds.
        self.get("STFB0", wad);
        self.get("STFB1", wad);
        self.get("STBAR", wad);

        // Face mugshots — all health tiers and directions.
        let dirs = ["ST", "TR", "TL", "OUC", "EVL", "KLL", "GOD", "DEA", "XDE"];
        let suffixes = ["STFST", "STFTL", "STFTR", "STFOUCH", "STFEVL", "STFKLL"];
        for tier in 0..=4 {
            for prefix in &suffixes {
                let name = format!("{prefix}{tier}0");
                self.get(&name, wad);
            }
        }
        self.get("STFGOD0", wad);
        self.get("STFDEAD0", wad);
        self.get("STFXDTH1", wad);
        let _ = dirs; // suppress unused warning
    }
}

impl Default for PatchCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_cache_is_empty() {
        let cache = PatchCache::new();
        assert!(cache.patches.is_empty());
    }

    #[test]
    fn get_missing_lump_returns_none() {
        let mut cache = PatchCache::new();
        let wad = WadStack::new();
        assert!(cache.get("NOTEXIST", &wad).is_none());
    }

    #[test]
    fn peek_sees_only_loaded_patches() {
        use crate::finale::tests::{iwad, patch};
        let wad = iwad(&[("STBAR", patch(8, 4, 7, 0, 0))]);
        let mut cache = PatchCache::new();
        assert!(
            cache.peek("STBAR").is_none(),
            "peek must not load from the WAD"
        );

        let loaded: *const PatchImage = cache.get("STBAR", &wad).expect("STBAR loads");
        let peeked = cache
            .peek("stbar")
            .expect("peek is case-insensitive like get");
        assert!(
            core::ptr::eq(loaded, peeked),
            "peek borrows the cached patch, not a copy"
        );
        assert_eq!((peeked.width, peeked.height), (8, 4));
        assert!(cache.peek("NOTEXIST").is_none());
    }

    #[test]
    fn get_returns_the_same_cached_patch_every_call() {
        use crate::finale::tests::{iwad, patch};
        let wad = iwad(&[("STTNUM0", patch(3, 5, 9, 0, 0))]);
        let mut cache = PatchCache::new();
        let first: *const PatchImage = cache.get("STTNUM0", &wad).expect("loads");
        let second: *const PatchImage = cache.get("STTNUM0", &wad).expect("cached");
        assert!(
            core::ptr::eq(first, second),
            "draws borrow one parsed patch"
        );
    }
}
