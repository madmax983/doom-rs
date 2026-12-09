//! Vanilla sound effect numbers (`sfxenum_t` in `sounds.h`).
//!
//! `mobjinfo` sound fields and `DeHackEd` `Thing` sound keys use these
//! numbers, so they follow vanilla `S_sfx[]` order exactly. Generated from
//! Chocolate Doom `sounds.c`.

/// A vanilla sound effect number. `SfxId::NONE` (0) means no sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct SfxId(pub u16);

/// Vanilla sound names in `sfxenum_t` order. The lump is `DS` + the name in
/// upper case.
pub const SFX_NAMES: [&str; 109] = [
    "none", "pistol", "shotgn", "sgcock", "dshtgn", "dbopn", "dbcls", "dbload", "plasma", "bfg",
    "sawup", "sawidl", "sawful", "sawhit", "rlaunc", "rxplod", "firsht", "firxpl", "pstart",
    "pstop", "doropn", "dorcls", "stnmov", "swtchn", "swtchx", "plpain", "dmpain", "popain",
    "vipain", "mnpain", "pepain", "slop", "itemup", "wpnup", "oof", "telept", "posit1", "posit2",
    "posit3", "bgsit1", "bgsit2", "sgtsit", "cacsit", "brssit", "cybsit", "spisit", "bspsit",
    "kntsit", "vilsit", "mansit", "pesit", "sklatk", "sgtatk", "skepch", "vilatk", "claw",
    "skeswg", "pldeth", "pdiehi", "podth1", "podth2", "podth3", "bgdth1", "bgdth2", "sgtdth",
    "cacdth", "skldth", "brsdth", "cybdth", "spidth", "bspdth", "vildth", "kntdth", "pedth",
    "skedth", "posact", "bgact", "dmact", "bspact", "bspwlk", "vilact", "noway", "barexp", "punch",
    "hoof", "metal", "chgun", "tink", "bdopn", "bdcls", "itmbk", "flame", "flamst", "getpow",
    "bospit", "boscub", "bossit", "bospn", "bosdth", "manatk", "mandth", "sssit", "ssdth",
    "keenpn", "keendt", "skeact", "skesit", "skeatk", "radio",
];

#[allow(
    missing_docs,
    reason = "each constant is the vanilla `sfx_` name of the same number"
)]
impl SfxId {
    pub const NONE: Self = Self(0);
    pub const PISTOL: Self = Self(1);
    pub const SHOTGN: Self = Self(2);
    pub const SGCOCK: Self = Self(3);
    pub const DSHTGN: Self = Self(4);
    pub const DBOPN: Self = Self(5);
    pub const DBCLS: Self = Self(6);
    pub const DBLOAD: Self = Self(7);
    pub const PLASMA: Self = Self(8);
    pub const BFG: Self = Self(9);
    pub const SAWUP: Self = Self(10);
    pub const SAWIDL: Self = Self(11);
    pub const SAWFUL: Self = Self(12);
    pub const SAWHIT: Self = Self(13);
    pub const RLAUNC: Self = Self(14);
    pub const RXPLOD: Self = Self(15);
    pub const FIRSHT: Self = Self(16);
    pub const FIRXPL: Self = Self(17);
    pub const PSTART: Self = Self(18);
    pub const PSTOP: Self = Self(19);
    pub const DOROPN: Self = Self(20);
    pub const DORCLS: Self = Self(21);
    pub const STNMOV: Self = Self(22);
    pub const SWTCHN: Self = Self(23);
    pub const SWTCHX: Self = Self(24);
    pub const PLPAIN: Self = Self(25);
    pub const DMPAIN: Self = Self(26);
    pub const POPAIN: Self = Self(27);
    pub const VIPAIN: Self = Self(28);
    pub const MNPAIN: Self = Self(29);
    pub const PEPAIN: Self = Self(30);
    pub const SLOP: Self = Self(31);
    pub const ITEMUP: Self = Self(32);
    pub const WPNUP: Self = Self(33);
    pub const OOF: Self = Self(34);
    pub const TELEPT: Self = Self(35);
    pub const POSIT1: Self = Self(36);
    pub const POSIT2: Self = Self(37);
    pub const POSIT3: Self = Self(38);
    pub const BGSIT1: Self = Self(39);
    pub const BGSIT2: Self = Self(40);
    pub const SGTSIT: Self = Self(41);
    pub const CACSIT: Self = Self(42);
    pub const BRSSIT: Self = Self(43);
    pub const CYBSIT: Self = Self(44);
    pub const SPISIT: Self = Self(45);
    pub const BSPSIT: Self = Self(46);
    pub const KNTSIT: Self = Self(47);
    pub const VILSIT: Self = Self(48);
    pub const MANSIT: Self = Self(49);
    pub const PESIT: Self = Self(50);
    pub const SKLATK: Self = Self(51);
    pub const SGTATK: Self = Self(52);
    pub const SKEPCH: Self = Self(53);
    pub const VILATK: Self = Self(54);
    pub const CLAW: Self = Self(55);
    pub const SKESWG: Self = Self(56);
    pub const PLDETH: Self = Self(57);
    pub const PDIEHI: Self = Self(58);
    pub const PODTH1: Self = Self(59);
    pub const PODTH2: Self = Self(60);
    pub const PODTH3: Self = Self(61);
    pub const BGDTH1: Self = Self(62);
    pub const BGDTH2: Self = Self(63);
    pub const SGTDTH: Self = Self(64);
    pub const CACDTH: Self = Self(65);
    pub const SKLDTH: Self = Self(66);
    pub const BRSDTH: Self = Self(67);
    pub const CYBDTH: Self = Self(68);
    pub const SPIDTH: Self = Self(69);
    pub const BSPDTH: Self = Self(70);
    pub const VILDTH: Self = Self(71);
    pub const KNTDTH: Self = Self(72);
    pub const PEDTH: Self = Self(73);
    pub const SKEDTH: Self = Self(74);
    pub const POSACT: Self = Self(75);
    pub const BGACT: Self = Self(76);
    pub const DMACT: Self = Self(77);
    pub const BSPACT: Self = Self(78);
    pub const BSPWLK: Self = Self(79);
    pub const VILACT: Self = Self(80);
    pub const NOWAY: Self = Self(81);
    pub const BAREXP: Self = Self(82);
    pub const PUNCH: Self = Self(83);
    pub const HOOF: Self = Self(84);
    pub const METAL: Self = Self(85);
    pub const CHGUN: Self = Self(86);
    pub const TINK: Self = Self(87);
    pub const BDOPN: Self = Self(88);
    pub const BDCLS: Self = Self(89);
    pub const ITMBK: Self = Self(90);
    pub const FLAME: Self = Self(91);
    pub const FLAMST: Self = Self(92);
    pub const GETPOW: Self = Self(93);
    pub const BOSPIT: Self = Self(94);
    pub const BOSCUB: Self = Self(95);
    pub const BOSSIT: Self = Self(96);
    pub const BOSPN: Self = Self(97);
    pub const BOSDTH: Self = Self(98);
    pub const MANATK: Self = Self(99);
    pub const MANDTH: Self = Self(100);
    pub const SSSIT: Self = Self(101);
    pub const SSDTH: Self = Self(102);
    pub const KEENPN: Self = Self(103);
    pub const KEENDT: Self = Self(104);
    pub const SKEACT: Self = Self(105);
    pub const SKESIT: Self = Self(106);
    pub const SKEATK: Self = Self(107);
    pub const RADIO: Self = Self(108);

    /// Number of vanilla sounds (`NUMSFX`).
    pub const COUNT: usize = 109;

    /// The vanilla sound name, such as `"pistol"`, or `None` past `NUMSFX`.
    #[must_use]
    pub fn name(self) -> Option<&'static str> {
        SFX_NAMES.get(usize::from(self.0)).copied()
    }

    /// The `DS*` lump that plays this sound, such as `"DSPISTOL"`, or `None`
    /// for [`SfxId::NONE`] and numbers past `NUMSFX`.
    #[must_use]
    pub fn lump(self) -> Option<SfxLump> {
        if self == Self::NONE {
            return None;
        }
        let name = self.name()?;
        let mut bytes = [0u8; 8];
        bytes[0] = b'D';
        bytes[1] = b'S';
        let mut len = 2;
        for (dst, src) in bytes[2..].iter_mut().zip(name.bytes()) {
            *dst = src.to_ascii_uppercase();
            len += 1;
        }
        Some(SfxLump { bytes, len })
    }
}

/// A `DS*` sound lump name, at most 8 ASCII characters (no allocation, so
/// the crate stays `no_std`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SfxLump {
    bytes: [u8; 8],
    len: usize,
}

impl SfxLump {
    /// The lump name, such as `"DSPISTOL"`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // Built from ASCII sound names, so always valid UTF-8.
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_matches_vanilla_sfxenum() {
        assert_eq!(SfxId::NONE.0, 0);
        assert_eq!(SfxId::PISTOL.0, 1);
        assert_eq!(SfxId::POSIT1.0, 36);
        assert_eq!(SfxId::RADIO.0, 108);
        assert_eq!(SFX_NAMES.len(), SfxId::COUNT);
    }

    #[test]
    fn lump_names() {
        assert_eq!(
            SfxId::PISTOL.lump().map(|l| l.as_str() == "DSPISTOL"),
            Some(true)
        );
        // Every vanilla name fits in an 8-character lump name.
        for i in 1..SfxId::COUNT {
            let id = SfxId(u16::try_from(i).unwrap_or(0));
            let lump = id.lump().expect("real sound");
            assert!(lump.as_str().starts_with("DS") && lump.as_str().len() <= 8);
        }
        assert_eq!(SfxId::NONE.lump(), None);
        assert_eq!(SfxId(500).lump(), None);
        assert_eq!(SfxId(500).name(), None);
    }
}
