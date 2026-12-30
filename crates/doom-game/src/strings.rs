//! Vanilla text strings (`d_englsh.h`) and the BEX `[STRINGS]` table.
//!
//! Generated from Chocolate Doom's `deh_bexstr.c` table and `d_englsh.h`
//! by a script; do not edit by hand. Every constant is the
//! original English string. Look strings up through
//! [`crate::tables::deh_string`] so a `DeHackEd` `Text` or `[STRINGS]`
//! replacement takes effect.

/// `D_DEVSTR`.
pub const D_DEVSTR: &str = "Development mode ON.\n";
/// `D_CDROM`.
pub const D_CDROM: &str = "CD-ROM Version: default.cfg from c:\\doomdata\n";
/// `QUITMSG`.
pub const QUITMSG: &str = "are you sure you want to\nquit this great game?";
/// `LOADNET`.
pub const LOADNET: &str = "you can't do load while in a net game!\n\npress a key.";
/// `QLOADNET`.
pub const QLOADNET: &str = "you can't quickload during a netgame!\n\npress a key.";
/// `QSAVESPOT`.
pub const QSAVESPOT: &str = "you haven't picked a quicksave slot yet!\n\npress a key.";
/// `SAVEDEAD`.
pub const SAVEDEAD: &str = "you can't save if you aren't playing!\n\npress a key.";
/// `QSPROMPT`.
pub const QSPROMPT: &str = "quicksave over your game named\n\n'%s'?\n\npress y or n.";
/// `QLPROMPT`.
pub const QLPROMPT: &str = "do you want to quickload the game named\n\n'%s'?\n\npress y or n.";
/// `NEWGAME`.
pub const NEWGAME: &str = "you can't start a new game\nwhile in a network game.\n\npress a key.";
/// `NIGHTMARE`.
pub const NIGHTMARE: &str =
    "are you sure? this skill level\nisn't even remotely fair.\n\npress y or n.";
/// `SWSTRING`.
pub const SWSTRING: &str = "this is the shareware version of doom.\n\nyou need to order the entire trilogy.\n\npress a key.";
/// `MSGOFF`.
pub const MSGOFF: &str = "Messages OFF";
/// `MSGON`.
pub const MSGON: &str = "Messages ON";
/// `NETEND`.
pub const NETEND: &str = "you can't end a netgame!\n\npress a key.";
/// `ENDGAME`.
pub const ENDGAME: &str = "are you sure you want to end the game?\n\npress y or n.";
/// `DETAILHI`.
pub const DETAILHI: &str = "High detail";
/// `DETAILLO`.
pub const DETAILLO: &str = "Low detail";
/// `GAMMALVL0`.
pub const GAMMALVL0: &str = "Gamma correction OFF";
/// `GAMMALVL1`.
pub const GAMMALVL1: &str = "Gamma correction level 1";
/// `GAMMALVL2`.
pub const GAMMALVL2: &str = "Gamma correction level 2";
/// `GAMMALVL3`.
pub const GAMMALVL3: &str = "Gamma correction level 3";
/// `GAMMALVL4`.
pub const GAMMALVL4: &str = "Gamma correction level 4";
/// `gammamsg`: the message for each gamma level.
pub const GAMMA_LEVELS: [&str; 5] = [GAMMALVL0, GAMMALVL1, GAMMALVL2, GAMMALVL3, GAMMALVL4];
/// `EMPTYSTRING`.
pub const EMPTYSTRING: &str = "empty slot";
/// `GGSAVED`.
pub const GGSAVED: &str = "game saved.";
/// `SAVEGAMENAME`.
pub const SAVEGAMENAME: &str = "doomsav";
/// `GOTARMOR`.
pub const GOTARMOR: &str = "Picked up the armor.";
/// `GOTMEGA`.
pub const GOTMEGA: &str = "Picked up the MegaArmor!";
/// `GOTHTHBONUS`.
pub const GOTHTHBONUS: &str = "Picked up a health bonus.";
/// `GOTARMBONUS`.
pub const GOTARMBONUS: &str = "Picked up an armor bonus.";
/// `GOTSTIM`.
pub const GOTSTIM: &str = "Picked up a stimpack.";
/// `GOTMEDINEED`.
pub const GOTMEDINEED: &str = "Picked up a medikit that you REALLY need!";
/// `GOTMEDIKIT`.
pub const GOTMEDIKIT: &str = "Picked up a medikit.";
/// `GOTSUPER`.
pub const GOTSUPER: &str = "Supercharge!";
/// `GOTBLUECARD`.
pub const GOTBLUECARD: &str = "Picked up a blue keycard.";
/// `GOTYELWCARD`.
pub const GOTYELWCARD: &str = "Picked up a yellow keycard.";
/// `GOTREDCARD`.
pub const GOTREDCARD: &str = "Picked up a red keycard.";
/// `GOTBLUESKUL`.
pub const GOTBLUESKUL: &str = "Picked up a blue skull key.";
/// `GOTYELWSKUL`.
pub const GOTYELWSKUL: &str = "Picked up a yellow skull key.";
/// `GOTREDSKULL`.
pub const GOTREDSKULL: &str = "Picked up a red skull key.";
/// `GOTINVUL`.
pub const GOTINVUL: &str = "Invulnerability!";
/// `GOTBERSERK`.
pub const GOTBERSERK: &str = "Berserk!";
/// `GOTINVIS`.
pub const GOTINVIS: &str = "Partial Invisibility";
/// `GOTSUIT`.
pub const GOTSUIT: &str = "Radiation Shielding Suit";
/// `GOTMAP`.
pub const GOTMAP: &str = "Computer Area Map";
/// `GOTVISOR`.
pub const GOTVISOR: &str = "Light Amplification Visor";
/// `GOTMSPHERE`.
pub const GOTMSPHERE: &str = "MegaSphere!";
/// `GOTCLIP`.
pub const GOTCLIP: &str = "Picked up a clip.";
/// `GOTCLIPBOX`.
pub const GOTCLIPBOX: &str = "Picked up a box of bullets.";
/// `GOTROCKET`.
pub const GOTROCKET: &str = "Picked up a rocket.";
/// `GOTROCKBOX`.
pub const GOTROCKBOX: &str = "Picked up a box of rockets.";
/// `GOTCELL`.
pub const GOTCELL: &str = "Picked up an energy cell.";
/// `GOTCELLBOX`.
pub const GOTCELLBOX: &str = "Picked up an energy cell pack.";
/// `GOTSHELLS`.
pub const GOTSHELLS: &str = "Picked up 4 shotgun shells.";
/// `GOTSHELLBOX`.
pub const GOTSHELLBOX: &str = "Picked up a box of shotgun shells.";
/// `GOTBACKPACK`.
pub const GOTBACKPACK: &str = "Picked up a backpack full of ammo!";
/// `GOTBFG9000`.
pub const GOTBFG9000: &str = "You got the BFG9000!  Oh, yes.";
/// `GOTCHAINGUN`.
pub const GOTCHAINGUN: &str = "You got the chaingun!";
/// `GOTCHAINSAW`.
pub const GOTCHAINSAW: &str = "A chainsaw!  Find some meat!";
/// `GOTLAUNCHER`.
pub const GOTLAUNCHER: &str = "You got the rocket launcher!";
/// `GOTPLASMA`.
pub const GOTPLASMA: &str = "You got the plasma gun!";
/// `GOTSHOTGUN`.
pub const GOTSHOTGUN: &str = "You got the shotgun!";
/// `GOTSHOTGUN2`.
pub const GOTSHOTGUN2: &str = "You got the super shotgun!";
/// `PD_BLUEO`.
pub const PD_BLUEO: &str = "You need a blue key to activate this object";
/// `PD_REDO`.
pub const PD_REDO: &str = "You need a red key to activate this object";
/// `PD_YELLOWO`.
pub const PD_YELLOWO: &str = "You need a yellow key to activate this object";
/// `PD_BLUEK`.
pub const PD_BLUEK: &str = "You need a blue key to open this door";
/// `PD_REDK`.
pub const PD_REDK: &str = "You need a red key to open this door";
/// `PD_YELLOWK`.
pub const PD_YELLOWK: &str = "You need a yellow key to open this door";
/// `HUSTR_MSGU`.
pub const HUSTR_MSGU: &str = "[Message unsent]";
/// `HUSTR_MESSAGESENT`.
pub const HUSTR_MESSAGESENT: &str = "[Message Sent]";
/// `HUSTR_CHATMACRO0`.
pub const HUSTR_CHATMACRO0: &str = "No";
/// `HUSTR_CHATMACRO1`.
pub const HUSTR_CHATMACRO1: &str = "I'm ready to kick butt!";
/// `HUSTR_CHATMACRO2`.
pub const HUSTR_CHATMACRO2: &str = "I'm OK.";
/// `HUSTR_CHATMACRO3`.
pub const HUSTR_CHATMACRO3: &str = "I'm not looking too good!";
/// `HUSTR_CHATMACRO4`.
pub const HUSTR_CHATMACRO4: &str = "Help!";
/// `HUSTR_CHATMACRO5`.
pub const HUSTR_CHATMACRO5: &str = "You suck!";
/// `HUSTR_CHATMACRO6`.
pub const HUSTR_CHATMACRO6: &str = "Next time, scumbag...";
/// `HUSTR_CHATMACRO7`.
pub const HUSTR_CHATMACRO7: &str = "Come here!";
/// `HUSTR_CHATMACRO8`.
pub const HUSTR_CHATMACRO8: &str = "I'll take care of it.";
/// `HUSTR_CHATMACRO9`.
pub const HUSTR_CHATMACRO9: &str = "Yes";
/// `HUSTR_TALKTOSELF1`.
pub const HUSTR_TALKTOSELF1: &str = "You mumble to yourself";
/// `HUSTR_TALKTOSELF2`.
pub const HUSTR_TALKTOSELF2: &str = "Who's there?";
/// `HUSTR_TALKTOSELF3`.
pub const HUSTR_TALKTOSELF3: &str = "You scare yourself";
/// `HUSTR_TALKTOSELF4`.
pub const HUSTR_TALKTOSELF4: &str = "You start to rave";
/// `HUSTR_TALKTOSELF5`.
pub const HUSTR_TALKTOSELF5: &str = "You've lost it...";
/// `HUSTR_PLRGREEN`.
pub const HUSTR_PLRGREEN: &str = "Green: ";
/// `HUSTR_PLRINDIGO`.
pub const HUSTR_PLRINDIGO: &str = "Indigo: ";
/// `HUSTR_PLRBROWN`.
pub const HUSTR_PLRBROWN: &str = "Brown: ";
/// `HUSTR_PLRRED`.
pub const HUSTR_PLRRED: &str = "Red: ";
/// `HUSTR_E1M1`.
pub const HUSTR_E1M1: &str = "E1M1: Hangar";
/// `HUSTR_E1M2`.
pub const HUSTR_E1M2: &str = "E1M2: Nuclear Plant";
/// `HUSTR_E1M3`.
pub const HUSTR_E1M3: &str = "E1M3: Toxin Refinery";
/// `HUSTR_E1M4`.
pub const HUSTR_E1M4: &str = "E1M4: Command Control";
/// `HUSTR_E1M5`.
pub const HUSTR_E1M5: &str = "E1M5: Phobos Lab";
/// `HUSTR_E1M6`.
pub const HUSTR_E1M6: &str = "E1M6: Central Processing";
/// `HUSTR_E1M7`.
pub const HUSTR_E1M7: &str = "E1M7: Computer Station";
/// `HUSTR_E1M8`.
pub const HUSTR_E1M8: &str = "E1M8: Phobos Anomaly";
/// `HUSTR_E1M9`.
pub const HUSTR_E1M9: &str = "E1M9: Military Base";
/// `HUSTR_E2M1`.
pub const HUSTR_E2M1: &str = "E2M1: Deimos Anomaly";
/// `HUSTR_E2M2`.
pub const HUSTR_E2M2: &str = "E2M2: Containment Area";
/// `HUSTR_E2M3`.
pub const HUSTR_E2M3: &str = "E2M3: Refinery";
/// `HUSTR_E2M4`.
pub const HUSTR_E2M4: &str = "E2M4: Deimos Lab";
/// `HUSTR_E2M5`.
pub const HUSTR_E2M5: &str = "E2M5: Command Center";
/// `HUSTR_E2M6`.
pub const HUSTR_E2M6: &str = "E2M6: Halls of the Damned";
/// `HUSTR_E2M7`.
pub const HUSTR_E2M7: &str = "E2M7: Spawning Vats";
/// `HUSTR_E2M8`.
pub const HUSTR_E2M8: &str = "E2M8: Tower of Babel";
/// `HUSTR_E2M9`.
pub const HUSTR_E2M9: &str = "E2M9: Fortress of Mystery";
/// `HUSTR_E3M1`.
pub const HUSTR_E3M1: &str = "E3M1: Hell Keep";
/// `HUSTR_E3M2`.
pub const HUSTR_E3M2: &str = "E3M2: Slough of Despair";
/// `HUSTR_E3M3`.
pub const HUSTR_E3M3: &str = "E3M3: Pandemonium";
/// `HUSTR_E3M4`.
pub const HUSTR_E3M4: &str = "E3M4: House of Pain";
/// `HUSTR_E3M5`.
pub const HUSTR_E3M5: &str = "E3M5: Unholy Cathedral";
/// `HUSTR_E3M6`.
pub const HUSTR_E3M6: &str = "E3M6: Mt. Erebus";
/// `HUSTR_E3M7`.
pub const HUSTR_E3M7: &str = "E3M7: Limbo";
/// `HUSTR_E3M8`.
pub const HUSTR_E3M8: &str = "E3M8: Dis";
/// `HUSTR_E3M9`.
pub const HUSTR_E3M9: &str = "E3M9: Warrens";
/// `HUSTR_E4M1`.
pub const HUSTR_E4M1: &str = "E4M1: Hell Beneath";
/// `HUSTR_E4M2`.
pub const HUSTR_E4M2: &str = "E4M2: Perfect Hatred";
/// `HUSTR_E4M3`.
pub const HUSTR_E4M3: &str = "E4M3: Sever The Wicked";
/// `HUSTR_E4M4`.
pub const HUSTR_E4M4: &str = "E4M4: Unruly Evil";
/// `HUSTR_E4M5`.
pub const HUSTR_E4M5: &str = "E4M5: They Will Repent";
/// `HUSTR_E4M6`.
pub const HUSTR_E4M6: &str = "E4M6: Against Thee Wickedly";
/// `HUSTR_E4M7`.
pub const HUSTR_E4M7: &str = "E4M7: And Hell Followed";
/// `HUSTR_E4M8`.
pub const HUSTR_E4M8: &str = "E4M8: Unto The Cruel";
/// `HUSTR_E4M9`.
pub const HUSTR_E4M9: &str = "E4M9: Fear";
/// `HUSTR_1`.
pub const HUSTR_1: &str = "level 1: entryway";
/// `HUSTR_2`.
pub const HUSTR_2: &str = "level 2: underhalls";
/// `HUSTR_3`.
pub const HUSTR_3: &str = "level 3: the gantlet";
/// `HUSTR_4`.
pub const HUSTR_4: &str = "level 4: the focus";
/// `HUSTR_5`.
pub const HUSTR_5: &str = "level 5: the waste tunnels";
/// `HUSTR_6`.
pub const HUSTR_6: &str = "level 6: the crusher";
/// `HUSTR_7`.
pub const HUSTR_7: &str = "level 7: dead simple";
/// `HUSTR_8`.
pub const HUSTR_8: &str = "level 8: tricks and traps";
/// `HUSTR_9`.
pub const HUSTR_9: &str = "level 9: the pit";
/// `HUSTR_10`.
pub const HUSTR_10: &str = "level 10: refueling base";
/// `HUSTR_11`.
pub const HUSTR_11: &str = "level 11: 'o' of destruction!";
/// `HUSTR_12`.
pub const HUSTR_12: &str = "level 12: the factory";
/// `HUSTR_13`.
pub const HUSTR_13: &str = "level 13: downtown";
/// `HUSTR_14`.
pub const HUSTR_14: &str = "level 14: the inmost dens";
/// `HUSTR_15`.
pub const HUSTR_15: &str = "level 15: industrial zone";
/// `HUSTR_16`.
pub const HUSTR_16: &str = "level 16: suburbs";
/// `HUSTR_17`.
pub const HUSTR_17: &str = "level 17: tenements";
/// `HUSTR_18`.
pub const HUSTR_18: &str = "level 18: the courtyard";
/// `HUSTR_19`.
pub const HUSTR_19: &str = "level 19: the citadel";
/// `HUSTR_20`.
pub const HUSTR_20: &str = "level 20: gotcha!";
/// `HUSTR_21`.
pub const HUSTR_21: &str = "level 21: nirvana";
/// `HUSTR_22`.
pub const HUSTR_22: &str = "level 22: the catacombs";
/// `HUSTR_23`.
pub const HUSTR_23: &str = "level 23: barrels o' fun";
/// `HUSTR_24`.
pub const HUSTR_24: &str = "level 24: the chasm";
/// `HUSTR_25`.
pub const HUSTR_25: &str = "level 25: bloodfalls";
/// `HUSTR_26`.
pub const HUSTR_26: &str = "level 26: the abandoned mines";
/// `HUSTR_27`.
pub const HUSTR_27: &str = "level 27: monster condo";
/// `HUSTR_28`.
pub const HUSTR_28: &str = "level 28: the spirit world";
/// `HUSTR_29`.
pub const HUSTR_29: &str = "level 29: the living end";
/// `HUSTR_30`.
pub const HUSTR_30: &str = "level 30: icon of sin";
/// `HUSTR_31`.
pub const HUSTR_31: &str = "level 31: wolfenstein";
/// `HUSTR_32`.
pub const HUSTR_32: &str = "level 32: grosse";
/// `PHUSTR_1`.
pub const PHUSTR_1: &str = "level 1: congo";
/// `PHUSTR_2`.
pub const PHUSTR_2: &str = "level 2: well of souls";
/// `PHUSTR_3`.
pub const PHUSTR_3: &str = "level 3: aztec";
/// `PHUSTR_4`.
pub const PHUSTR_4: &str = "level 4: caged";
/// `PHUSTR_5`.
pub const PHUSTR_5: &str = "level 5: ghost town";
/// `PHUSTR_6`.
pub const PHUSTR_6: &str = "level 6: baron's lair";
/// `PHUSTR_7`.
pub const PHUSTR_7: &str = "level 7: caughtyard";
/// `PHUSTR_8`.
pub const PHUSTR_8: &str = "level 8: realm";
/// `PHUSTR_9`.
pub const PHUSTR_9: &str = "level 9: abattoire";
/// `PHUSTR_10`.
pub const PHUSTR_10: &str = "level 10: onslaught";
/// `PHUSTR_11`.
pub const PHUSTR_11: &str = "level 11: hunted";
/// `PHUSTR_12`.
pub const PHUSTR_12: &str = "level 12: speed";
/// `PHUSTR_13`.
pub const PHUSTR_13: &str = "level 13: the crypt";
/// `PHUSTR_14`.
pub const PHUSTR_14: &str = "level 14: genesis";
/// `PHUSTR_15`.
pub const PHUSTR_15: &str = "level 15: the twilight";
/// `PHUSTR_16`.
pub const PHUSTR_16: &str = "level 16: the omen";
/// `PHUSTR_17`.
pub const PHUSTR_17: &str = "level 17: compound";
/// `PHUSTR_18`.
pub const PHUSTR_18: &str = "level 18: neurosphere";
/// `PHUSTR_19`.
pub const PHUSTR_19: &str = "level 19: nme";
/// `PHUSTR_20`.
pub const PHUSTR_20: &str = "level 20: the death domain";
/// `PHUSTR_21`.
pub const PHUSTR_21: &str = "level 21: slayer";
/// `PHUSTR_22`.
pub const PHUSTR_22: &str = "level 22: impossible mission";
/// `PHUSTR_23`.
pub const PHUSTR_23: &str = "level 23: tombstone";
/// `PHUSTR_24`.
pub const PHUSTR_24: &str = "level 24: the final frontier";
/// `PHUSTR_25`.
pub const PHUSTR_25: &str = "level 25: the temple of darkness";
/// `PHUSTR_26`.
pub const PHUSTR_26: &str = "level 26: bunker";
/// `PHUSTR_27`.
pub const PHUSTR_27: &str = "level 27: anti-christ";
/// `PHUSTR_28`.
pub const PHUSTR_28: &str = "level 28: the sewers";
/// `PHUSTR_29`.
pub const PHUSTR_29: &str = "level 29: odyssey of noises";
/// `PHUSTR_30`.
pub const PHUSTR_30: &str = "level 30: the gateway of hell";
/// `PHUSTR_31`.
pub const PHUSTR_31: &str = "level 31: cyberden";
/// `PHUSTR_32`.
pub const PHUSTR_32: &str = "level 32: go 2 it";
/// `THUSTR_1`.
pub const THUSTR_1: &str = "level 1: system control";
/// `THUSTR_2`.
pub const THUSTR_2: &str = "level 2: human bbq";
/// `THUSTR_3`.
pub const THUSTR_3: &str = "level 3: power control";
/// `THUSTR_4`.
pub const THUSTR_4: &str = "level 4: wormhole";
/// `THUSTR_5`.
pub const THUSTR_5: &str = "level 5: hanger";
/// `THUSTR_6`.
pub const THUSTR_6: &str = "level 6: open season";
/// `THUSTR_7`.
pub const THUSTR_7: &str = "level 7: prison";
/// `THUSTR_8`.
pub const THUSTR_8: &str = "level 8: metal";
/// `THUSTR_9`.
pub const THUSTR_9: &str = "level 9: stronghold";
/// `THUSTR_10`.
pub const THUSTR_10: &str = "level 10: redemption";
/// `THUSTR_11`.
pub const THUSTR_11: &str = "level 11: storage facility";
/// `THUSTR_12`.
pub const THUSTR_12: &str = "level 12: crater";
/// `THUSTR_13`.
pub const THUSTR_13: &str = "level 13: nukage processing";
/// `THUSTR_14`.
pub const THUSTR_14: &str = "level 14: steel works";
/// `THUSTR_15`.
pub const THUSTR_15: &str = "level 15: dead zone";
/// `THUSTR_16`.
pub const THUSTR_16: &str = "level 16: deepest reaches";
/// `THUSTR_17`.
pub const THUSTR_17: &str = "level 17: processing area";
/// `THUSTR_18`.
pub const THUSTR_18: &str = "level 18: mill";
/// `THUSTR_19`.
pub const THUSTR_19: &str = "level 19: shipping/respawning";
/// `THUSTR_20`.
pub const THUSTR_20: &str = "level 20: central processing";
/// `THUSTR_21`.
pub const THUSTR_21: &str = "level 21: administration center";
/// `THUSTR_22`.
pub const THUSTR_22: &str = "level 22: habitat";
/// `THUSTR_23`.
pub const THUSTR_23: &str = "level 23: lunar mining project";
/// `THUSTR_24`.
pub const THUSTR_24: &str = "level 24: quarry";
/// `THUSTR_25`.
pub const THUSTR_25: &str = "level 25: baron's den";
/// `THUSTR_26`.
pub const THUSTR_26: &str = "level 26: ballistyx";
/// `THUSTR_27`.
pub const THUSTR_27: &str = "level 27: mount pain";
/// `THUSTR_28`.
pub const THUSTR_28: &str = "level 28: heck";
/// `THUSTR_29`.
pub const THUSTR_29: &str = "level 29: river styx";
/// `THUSTR_30`.
pub const THUSTR_30: &str = "level 30: last call";
/// `THUSTR_31`.
pub const THUSTR_31: &str = "level 31: pharaoh";
/// `THUSTR_32`.
pub const THUSTR_32: &str = "level 32: caribbean";
/// `AMSTR_FOLLOWON`.
pub const AMSTR_FOLLOWON: &str = "Follow Mode ON";
/// `AMSTR_FOLLOWOFF`.
pub const AMSTR_FOLLOWOFF: &str = "Follow Mode OFF";
/// `AMSTR_GRIDON`.
pub const AMSTR_GRIDON: &str = "Grid ON";
/// `AMSTR_GRIDOFF`.
pub const AMSTR_GRIDOFF: &str = "Grid OFF";
/// `AMSTR_MARKEDSPOT`.
pub const AMSTR_MARKEDSPOT: &str = "Marked Spot";
/// `AMSTR_MARKSCLEARED`.
pub const AMSTR_MARKSCLEARED: &str = "All Marks Cleared";
/// `STSTR_MUS`.
pub const STSTR_MUS: &str = "Music Change";
/// `STSTR_NOMUS`.
pub const STSTR_NOMUS: &str = "IMPOSSIBLE SELECTION";
/// `STSTR_DQDON`.
pub const STSTR_DQDON: &str = "Degreelessness Mode On";
/// `STSTR_DQDOFF`.
pub const STSTR_DQDOFF: &str = "Degreelessness Mode Off";
/// `STSTR_KFAADDED`.
pub const STSTR_KFAADDED: &str = "Very Happy Ammo Added";
/// `STSTR_FAADDED`.
pub const STSTR_FAADDED: &str = "Ammo (no keys) Added";
/// `STSTR_NCON`.
pub const STSTR_NCON: &str = "No Clipping Mode ON";
/// `STSTR_NCOFF`.
pub const STSTR_NCOFF: &str = "No Clipping Mode OFF";
/// `STSTR_BEHOLD`.
pub const STSTR_BEHOLD: &str = "inVuln, Str, Inviso, Rad, Allmap, or Lite-amp";
/// `STSTR_BEHOLDX`.
pub const STSTR_BEHOLDX: &str = "Power-up Toggled";
/// `STSTR_CHOPPERS`.
pub const STSTR_CHOPPERS: &str = "... doesn't suck - GM";
/// `STSTR_CLEV`.
pub const STSTR_CLEV: &str = "Changing Level...";
/// `E1TEXT`.
pub const E1TEXT: &str = "Once you beat the big badasses and\nclean out the moon base you're supposed\nto win, aren't you? Aren't you? Where's\nyour fat reward and ticket home? What\nthe hell is this? It's not supposed to\nend this way!\n\nIt stinks like rotten meat, but looks\nlike the lost Deimos base.  Looks like\nyou're stuck on The Shores of Hell.\nThe only way out is through.\n\nTo continue the DOOM experience, play\nThe Shores of Hell and its amazing\nsequel, Inferno!\n";
/// `E2TEXT`.
pub const E2TEXT: &str = "You've done it! The hideous cyber-\ndemon lord that ruled the lost Deimos\nmoon base has been slain and you\nare triumphant! But ... where are\nyou? You clamber to the edge of the\nmoon and look down to see the awful\ntruth.\n\nDeimos floats above Hell itself!\nYou've never heard of anyone escaping\nfrom Hell, but you'll make the bastards\nsorry they ever heard of you! Quickly,\nyou rappel down to  the surface of\nHell.\n\nNow, it's on to the final chapter of\nDOOM! -- Inferno.";
/// `E3TEXT`.
pub const E3TEXT: &str = "The loathsome spiderdemon that\nmasterminded the invasion of the moon\nbases and caused so much death has had\nits ass kicked for all time.\n\nA hidden doorway opens and you enter.\nYou've proven too tough for Hell to\ncontain, and now Hell at last plays\nfair -- for you emerge from the door\nto see the green fields of Earth!\nHome at last.\n\nYou wonder what's been happening on\nEarth while you were battling evil\nunleashed. It's good that no Hell-\nspawn could have come through that\ndoor with you ...";
/// `E4TEXT`.
pub const E4TEXT: &str = "the spider mastermind must have sent forth\nits legions of hellspawn before your\nfinal confrontation with that terrible\nbeast from hell.  but you stepped forward\nand brought forth eternal damnation and\nsuffering upon the horde as a true hero\nwould in the face of something so evil.\n\nbesides, someone was gonna pay for what\nhappened to daisy, your pet rabbit.\n\nbut now, you see spread before you more\npotential pain and gibbitude as a nation\nof demons run amok among our cities.\n\nnext stop, hell on earth!";
/// `C1TEXT`.
pub const C1TEXT: &str = "YOU HAVE ENTERED DEEPLY INTO THE INFESTED\nSTARPORT. BUT SOMETHING IS WRONG. THE\nMONSTERS HAVE BROUGHT THEIR OWN REALITY\nWITH THEM, AND THE STARPORT'S TECHNOLOGY\nIS BEING SUBVERTED BY THEIR PRESENCE.\n\nAHEAD, YOU SEE AN OUTPOST OF HELL, A\nFORTIFIED ZONE. IF YOU CAN GET PAST IT,\nYOU CAN PENETRATE INTO THE HAUNTED HEART\nOF THE STARBASE AND FIND THE CONTROLLING\nSWITCH WHICH HOLDS EARTH'S POPULATION\nHOSTAGE.";
/// `C2TEXT`.
pub const C2TEXT: &str = "YOU HAVE WON! YOUR VICTORY HAS ENABLED\nHUMANKIND TO EVACUATE EARTH AND ESCAPE\nTHE NIGHTMARE.  NOW YOU ARE THE ONLY\nHUMAN LEFT ON THE FACE OF THE PLANET.\nCANNIBAL MUTATIONS, CARNIVOROUS ALIENS,\nAND EVIL SPIRITS ARE YOUR ONLY NEIGHBORS.\nYOU SIT BACK AND WAIT FOR DEATH, CONTENT\nTHAT YOU HAVE SAVED YOUR SPECIES.\n\nBUT THEN, EARTH CONTROL BEAMS DOWN A\nMESSAGE FROM SPACE: \"SENSORS HAVE LOCATED\nTHE SOURCE OF THE ALIEN INVASION. IF YOU\nGO THERE, YOU MAY BE ABLE TO BLOCK THEIR\nENTRY.  THE ALIEN BASE IS IN THE HEART OF\nYOUR OWN HOME CITY, NOT FAR FROM THE\nSTARPORT.\" SLOWLY AND PAINFULLY YOU GET\nUP AND RETURN TO THE FRAY.";
/// `C3TEXT`.
pub const C3TEXT: &str = "YOU ARE AT THE CORRUPT HEART OF THE CITY,\nSURROUNDED BY THE CORPSES OF YOUR ENEMIES.\nYOU SEE NO WAY TO DESTROY THE CREATURES'\nENTRYWAY ON THIS SIDE, SO YOU CLENCH YOUR\nTEETH AND PLUNGE THROUGH IT.\n\nTHERE MUST BE A WAY TO CLOSE IT ON THE\nOTHER SIDE. WHAT DO YOU CARE IF YOU'VE\nGOT TO GO THROUGH HELL TO GET TO IT?";
/// `C4TEXT`.
pub const C4TEXT: &str = "THE HORRENDOUS VISAGE OF THE BIGGEST\nDEMON YOU'VE EVER SEEN CRUMBLES BEFORE\nYOU, AFTER YOU PUMP YOUR ROCKETS INTO\nHIS EXPOSED BRAIN. THE MONSTER SHRIVELS\nUP AND DIES, ITS THRASHING LIMBS\nDEVASTATING UNTOLD MILES OF HELL'S\nSURFACE.\n\nYOU'VE DONE IT. THE INVASION IS OVER.\nEARTH IS SAVED. HELL IS A WRECK. YOU\nWONDER WHERE BAD FOLKS WILL GO WHEN THEY\nDIE, NOW. WIPING THE SWEAT FROM YOUR\nFOREHEAD YOU BEGIN THE LONG TREK BACK\nHOME. REBUILDING EARTH OUGHT TO BE A\nLOT MORE FUN THAN RUINING IT WAS.\n";
/// `C5TEXT`.
pub const C5TEXT: &str = "CONGRATULATIONS, YOU'VE FOUND THE SECRET\nLEVEL! LOOKS LIKE IT'S BEEN BUILT BY\nHUMANS, RATHER THAN DEMONS. YOU WONDER\nWHO THE INMATES OF THIS CORNER OF HELL\nWILL BE.";
/// `C6TEXT`.
pub const C6TEXT: &str = "CONGRATULATIONS, YOU'VE FOUND THE\nSUPER SECRET LEVEL!  YOU'D BETTER\nBLAZE THROUGH THIS ONE!\n";
/// `P1TEXT`.
pub const P1TEXT: &str = "You gloat over the steaming carcass of the\nGuardian.  With its death, you've wrested\nthe Accelerator from the stinking claws\nof Hell.  You relax and glance around the\nroom.  Damn!  There was supposed to be at\nleast one working prototype, but you can't\nsee it. The demons must have taken it.\n\nYou must find the prototype, or all your\nstruggles will have been wasted. Keep\nmoving, keep fighting, keep killing.\nOh yes, keep living, too.";
/// `P2TEXT`.
pub const P2TEXT: &str = "Even the deadly Arch-Vile labyrinth could\nnot stop you, and you've gotten to the\nprototype Accelerator which is soon\nefficiently and permanently deactivated.\n\nYou're good at that kind of thing.";
/// `P3TEXT`.
pub const P3TEXT: &str = "You've bashed and battered your way into\nthe heart of the devil-hive.  Time for a\nSearch-and-Destroy mission, aimed at the\nGatekeeper, whose foul offspring is\ncascading to Earth.  Yeah, he's bad. But\nyou know who's worse!\n\nGrinning evilly, you check your gear, and\nget ready to give the bastard a little Hell\nof your own making!";
/// `P4TEXT`.
pub const P4TEXT: &str = "The Gatekeeper's evil face is splattered\nall over the place.  As its tattered corpse\ncollapses, an inverted Gate forms and\nsucks down the shards of the last\nprototype Accelerator, not to mention the\nfew remaining demons.  You're done. Hell\nhas gone back to pounding bad dead folks \ninstead of good live ones.  Remember to\ntell your grandkids to put a rocket\nlauncher in your coffin. If you go to Hell\nwhen you die, you'll need it for some\nfinal cleaning-up ...";
/// `P5TEXT`.
pub const P5TEXT: &str = "You've found the second-hardest level we\ngot. Hope you have a saved game a level or\ntwo previous.  If not, be prepared to die\naplenty. For master marines only.";
/// `P6TEXT`.
pub const P6TEXT: &str = "Betcha wondered just what WAS the hardest\nlevel we had ready for ya?  Now you know.\nNo one gets out alive.";
/// `T1TEXT`.
pub const T1TEXT: &str = "You've fought your way out of the infested\nexperimental labs.   It seems that UAC has\nonce again gulped it down.  With their\nhigh turnover, it must be hard for poor\nold UAC to buy corporate health insurance\nnowadays..\n\nAhead lies the military complex, now\nswarming with diseased horrors hot to get\ntheir teeth into you. With luck, the\ncomplex still has some warlike ordnance\nlaying around.";
/// `T2TEXT`.
pub const T2TEXT: &str = "You hear the grinding of heavy machinery\nahead.  You sure hope they're not stamping\nout new hellspawn, but you're ready to\nream out a whole herd if you have to.\nThey might be planning a blood feast, but\nyou feel about as mean as two thousand\nmaniacs packed into one mad killer.\n\nYou don't plan to go down easy.";
/// `T3TEXT`.
pub const T3TEXT: &str = "The vista opening ahead looks real damn\nfamiliar. Smells familiar, too -- like\nfried excrement. You didn't like this\nplace before, and you sure as hell ain't\nplanning to like it now. The more you\nbrood on it, the madder you get.\nHefting your gun, an evil grin trickles\nonto your face. Time to take some names.";
/// `T4TEXT`.
pub const T4TEXT: &str = "Suddenly, all is silent, from one horizon\nto the other. The agonizing echo of Hell\nfades away, the nightmare sky turns to\nblue, the heaps of monster corpses start \nto evaporate along with the evil stench \nthat filled the air. Jeeze, maybe you've\ndone it. Have you really won?\n\nSomething rumbles in the distance.\nA blue light begins to glow inside the\nruined skull of the demon-spitter.";
/// `T5TEXT`.
pub const T5TEXT: &str = "What now? Looks totally different. Kind\nof like King Tut's condo. Well,\nwhatever's here can't be any worse\nthan usual. Can it?  Or maybe it's best\nto let sleeping gods lie..";
/// `T6TEXT`.
pub const T6TEXT: &str = "Time for a vacation. You've burst the\nbowels of hell and by golly you're ready\nfor a break. You mutter to yourself,\nMaybe someone else can kick Hell's ass\nnext time around. Ahead lies a quiet town,\nwith peaceful flowing water, quaint\nbuildings, and presumably no Hellspawn.\n\nAs you step off the transport, you hear\nthe stomp of a cyberdemon's iron shoe.";
/// `CC_ZOMBIE`.
pub const CC_ZOMBIE: &str = "ZOMBIEMAN";
/// `CC_SHOTGUN`.
pub const CC_SHOTGUN: &str = "SHOTGUN GUY";
/// `CC_HEAVY`.
pub const CC_HEAVY: &str = "HEAVY WEAPON DUDE";
/// `CC_IMP`.
pub const CC_IMP: &str = "IMP";
/// `CC_DEMON`.
pub const CC_DEMON: &str = "DEMON";
/// `CC_LOST`.
pub const CC_LOST: &str = "LOST SOUL";
/// `CC_CACO`.
pub const CC_CACO: &str = "CACODEMON";
/// `CC_HELL`.
pub const CC_HELL: &str = "HELL KNIGHT";
/// `CC_BARON`.
pub const CC_BARON: &str = "BARON OF HELL";
/// `CC_ARACH`.
pub const CC_ARACH: &str = "ARACHNOTRON";
/// `CC_PAIN`.
pub const CC_PAIN: &str = "PAIN ELEMENTAL";
/// `CC_REVEN`.
pub const CC_REVEN: &str = "REVENANT";
/// `CC_MANCU`.
pub const CC_MANCU: &str = "MANCUBUS";
/// `CC_ARCH`.
pub const CC_ARCH: &str = "ARCH-VILE";
/// `CC_SPIDER`.
pub const CC_SPIDER: &str = "THE SPIDER MASTERMIND";
/// `CC_CYBER`.
pub const CC_CYBER: &str = "THE CYBERDEMON";
/// `CC_HERO`.
pub const CC_HERO: &str = "OUR HERO";
/// `BGFLATE1`.
pub const BGFLATE1: &str = "FLOOR4_8";
/// `BGFLATE2`.
pub const BGFLATE2: &str = "SFLR6_1";
/// `BGFLATE3`.
pub const BGFLATE3: &str = "MFLR8_4";
/// `BGFLATE4`.
pub const BGFLATE4: &str = "MFLR8_3";
/// `BGFLAT06`.
pub const BGFLAT06: &str = "SLIME16";
/// `BGFLAT11`.
pub const BGFLAT11: &str = "RROCK14";
/// `BGFLAT20`.
pub const BGFLAT20: &str = "RROCK07";
/// `BGFLAT30`.
pub const BGFLAT30: &str = "RROCK17";
/// `BGFLAT15`.
pub const BGFLAT15: &str = "RROCK13";
/// `BGFLAT31`.
pub const BGFLAT31: &str = "RROCK19";
/// `BGCASTCALL`.
pub const BGCASTCALL: &str = "BOSSBACK";

/// The BEX `[STRINGS]` mnemonics and the original strings they name, in
/// the order of Chocolate Doom's `bex_stringtable`.
pub const BEX_STRINGS: &[(&str, &str)] = &[
    ("D_DEVSTR", D_DEVSTR),
    ("D_CDROM", D_CDROM),
    ("QUITMSG", QUITMSG),
    ("LOADNET", LOADNET),
    ("QLOADNET", QLOADNET),
    ("QSAVESPOT", QSAVESPOT),
    ("SAVEDEAD", SAVEDEAD),
    ("QSPROMPT", QSPROMPT),
    ("QLPROMPT", QLPROMPT),
    ("NEWGAME", NEWGAME),
    ("NIGHTMARE", NIGHTMARE),
    ("SWSTRING", SWSTRING),
    ("MSGOFF", MSGOFF),
    ("MSGON", MSGON),
    ("NETEND", NETEND),
    ("ENDGAME", ENDGAME),
    ("DETAILHI", DETAILHI),
    ("DETAILLO", DETAILLO),
    ("GAMMALVL0", GAMMALVL0),
    ("GAMMALVL1", GAMMALVL1),
    ("GAMMALVL2", GAMMALVL2),
    ("GAMMALVL3", GAMMALVL3),
    ("GAMMALVL4", GAMMALVL4),
    ("EMPTYSTRING", EMPTYSTRING),
    ("GGSAVED", GGSAVED),
    ("SAVEGAMENAME", SAVEGAMENAME),
    ("GOTARMOR", GOTARMOR),
    ("GOTMEGA", GOTMEGA),
    ("GOTHTHBONUS", GOTHTHBONUS),
    ("GOTARMBONUS", GOTARMBONUS),
    ("GOTSTIM", GOTSTIM),
    ("GOTMEDINEED", GOTMEDINEED),
    ("GOTMEDIKIT", GOTMEDIKIT),
    ("GOTSUPER", GOTSUPER),
    ("GOTBLUECARD", GOTBLUECARD),
    ("GOTYELWCARD", GOTYELWCARD),
    ("GOTREDCARD", GOTREDCARD),
    ("GOTBLUESKUL", GOTBLUESKUL),
    ("GOTYELWSKUL", GOTYELWSKUL),
    ("GOTREDSKULL", GOTREDSKULL),
    ("GOTINVUL", GOTINVUL),
    ("GOTBERSERK", GOTBERSERK),
    ("GOTINVIS", GOTINVIS),
    ("GOTSUIT", GOTSUIT),
    ("GOTMAP", GOTMAP),
    ("GOTVISOR", GOTVISOR),
    ("GOTMSPHERE", GOTMSPHERE),
    ("GOTCLIP", GOTCLIP),
    ("GOTCLIPBOX", GOTCLIPBOX),
    ("GOTROCKET", GOTROCKET),
    ("GOTROCKBOX", GOTROCKBOX),
    ("GOTCELL", GOTCELL),
    ("GOTCELLBOX", GOTCELLBOX),
    ("GOTSHELLS", GOTSHELLS),
    ("GOTSHELLBOX", GOTSHELLBOX),
    ("GOTBACKPACK", GOTBACKPACK),
    ("GOTBFG9000", GOTBFG9000),
    ("GOTCHAINGUN", GOTCHAINGUN),
    ("GOTCHAINSAW", GOTCHAINSAW),
    ("GOTLAUNCHER", GOTLAUNCHER),
    ("GOTPLASMA", GOTPLASMA),
    ("GOTSHOTGUN", GOTSHOTGUN),
    ("GOTSHOTGUN2", GOTSHOTGUN2),
    ("PD_BLUEO", PD_BLUEO),
    ("PD_REDO", PD_REDO),
    ("PD_YELLOWO", PD_YELLOWO),
    ("PD_BLUEK", PD_BLUEK),
    ("PD_REDK", PD_REDK),
    ("PD_YELLOWK", PD_YELLOWK),
    ("HUSTR_MSGU", HUSTR_MSGU),
    ("HUSTR_MESSAGESENT", HUSTR_MESSAGESENT),
    ("HUSTR_CHATMACRO0", HUSTR_CHATMACRO0),
    ("HUSTR_CHATMACRO1", HUSTR_CHATMACRO1),
    ("HUSTR_CHATMACRO2", HUSTR_CHATMACRO2),
    ("HUSTR_CHATMACRO3", HUSTR_CHATMACRO3),
    ("HUSTR_CHATMACRO4", HUSTR_CHATMACRO4),
    ("HUSTR_CHATMACRO5", HUSTR_CHATMACRO5),
    ("HUSTR_CHATMACRO6", HUSTR_CHATMACRO6),
    ("HUSTR_CHATMACRO7", HUSTR_CHATMACRO7),
    ("HUSTR_CHATMACRO8", HUSTR_CHATMACRO8),
    ("HUSTR_CHATMACRO9", HUSTR_CHATMACRO9),
    ("HUSTR_TALKTOSELF1", HUSTR_TALKTOSELF1),
    ("HUSTR_TALKTOSELF2", HUSTR_TALKTOSELF2),
    ("HUSTR_TALKTOSELF3", HUSTR_TALKTOSELF3),
    ("HUSTR_TALKTOSELF4", HUSTR_TALKTOSELF4),
    ("HUSTR_TALKTOSELF5", HUSTR_TALKTOSELF5),
    ("HUSTR_PLRGREEN", HUSTR_PLRGREEN),
    ("HUSTR_PLRINDIGO", HUSTR_PLRINDIGO),
    ("HUSTR_PLRBROWN", HUSTR_PLRBROWN),
    ("HUSTR_PLRRED", HUSTR_PLRRED),
    ("HUSTR_E1M1", HUSTR_E1M1),
    ("HUSTR_E1M2", HUSTR_E1M2),
    ("HUSTR_E1M3", HUSTR_E1M3),
    ("HUSTR_E1M4", HUSTR_E1M4),
    ("HUSTR_E1M5", HUSTR_E1M5),
    ("HUSTR_E1M6", HUSTR_E1M6),
    ("HUSTR_E1M7", HUSTR_E1M7),
    ("HUSTR_E1M8", HUSTR_E1M8),
    ("HUSTR_E1M9", HUSTR_E1M9),
    ("HUSTR_E2M1", HUSTR_E2M1),
    ("HUSTR_E2M2", HUSTR_E2M2),
    ("HUSTR_E2M3", HUSTR_E2M3),
    ("HUSTR_E2M4", HUSTR_E2M4),
    ("HUSTR_E2M5", HUSTR_E2M5),
    ("HUSTR_E2M6", HUSTR_E2M6),
    ("HUSTR_E2M7", HUSTR_E2M7),
    ("HUSTR_E2M8", HUSTR_E2M8),
    ("HUSTR_E2M9", HUSTR_E2M9),
    ("HUSTR_E3M1", HUSTR_E3M1),
    ("HUSTR_E3M2", HUSTR_E3M2),
    ("HUSTR_E3M3", HUSTR_E3M3),
    ("HUSTR_E3M4", HUSTR_E3M4),
    ("HUSTR_E3M5", HUSTR_E3M5),
    ("HUSTR_E3M6", HUSTR_E3M6),
    ("HUSTR_E3M7", HUSTR_E3M7),
    ("HUSTR_E3M8", HUSTR_E3M8),
    ("HUSTR_E3M9", HUSTR_E3M9),
    ("HUSTR_E4M1", HUSTR_E4M1),
    ("HUSTR_E4M2", HUSTR_E4M2),
    ("HUSTR_E4M3", HUSTR_E4M3),
    ("HUSTR_E4M4", HUSTR_E4M4),
    ("HUSTR_E4M5", HUSTR_E4M5),
    ("HUSTR_E4M6", HUSTR_E4M6),
    ("HUSTR_E4M7", HUSTR_E4M7),
    ("HUSTR_E4M8", HUSTR_E4M8),
    ("HUSTR_E4M9", HUSTR_E4M9),
    ("HUSTR_1", HUSTR_1),
    ("HUSTR_2", HUSTR_2),
    ("HUSTR_3", HUSTR_3),
    ("HUSTR_4", HUSTR_4),
    ("HUSTR_5", HUSTR_5),
    ("HUSTR_6", HUSTR_6),
    ("HUSTR_7", HUSTR_7),
    ("HUSTR_8", HUSTR_8),
    ("HUSTR_9", HUSTR_9),
    ("HUSTR_10", HUSTR_10),
    ("HUSTR_11", HUSTR_11),
    ("HUSTR_12", HUSTR_12),
    ("HUSTR_13", HUSTR_13),
    ("HUSTR_14", HUSTR_14),
    ("HUSTR_15", HUSTR_15),
    ("HUSTR_16", HUSTR_16),
    ("HUSTR_17", HUSTR_17),
    ("HUSTR_18", HUSTR_18),
    ("HUSTR_19", HUSTR_19),
    ("HUSTR_20", HUSTR_20),
    ("HUSTR_21", HUSTR_21),
    ("HUSTR_22", HUSTR_22),
    ("HUSTR_23", HUSTR_23),
    ("HUSTR_24", HUSTR_24),
    ("HUSTR_25", HUSTR_25),
    ("HUSTR_26", HUSTR_26),
    ("HUSTR_27", HUSTR_27),
    ("HUSTR_28", HUSTR_28),
    ("HUSTR_29", HUSTR_29),
    ("HUSTR_30", HUSTR_30),
    ("HUSTR_31", HUSTR_31),
    ("HUSTR_32", HUSTR_32),
    ("PHUSTR_1", PHUSTR_1),
    ("PHUSTR_2", PHUSTR_2),
    ("PHUSTR_3", PHUSTR_3),
    ("PHUSTR_4", PHUSTR_4),
    ("PHUSTR_5", PHUSTR_5),
    ("PHUSTR_6", PHUSTR_6),
    ("PHUSTR_7", PHUSTR_7),
    ("PHUSTR_8", PHUSTR_8),
    ("PHUSTR_9", PHUSTR_9),
    ("PHUSTR_10", PHUSTR_10),
    ("PHUSTR_11", PHUSTR_11),
    ("PHUSTR_12", PHUSTR_12),
    ("PHUSTR_13", PHUSTR_13),
    ("PHUSTR_14", PHUSTR_14),
    ("PHUSTR_15", PHUSTR_15),
    ("PHUSTR_16", PHUSTR_16),
    ("PHUSTR_17", PHUSTR_17),
    ("PHUSTR_18", PHUSTR_18),
    ("PHUSTR_19", PHUSTR_19),
    ("PHUSTR_20", PHUSTR_20),
    ("PHUSTR_21", PHUSTR_21),
    ("PHUSTR_22", PHUSTR_22),
    ("PHUSTR_23", PHUSTR_23),
    ("PHUSTR_24", PHUSTR_24),
    ("PHUSTR_25", PHUSTR_25),
    ("PHUSTR_26", PHUSTR_26),
    ("PHUSTR_27", PHUSTR_27),
    ("PHUSTR_28", PHUSTR_28),
    ("PHUSTR_29", PHUSTR_29),
    ("PHUSTR_30", PHUSTR_30),
    ("PHUSTR_31", PHUSTR_31),
    ("PHUSTR_32", PHUSTR_32),
    ("THUSTR_1", THUSTR_1),
    ("THUSTR_2", THUSTR_2),
    ("THUSTR_3", THUSTR_3),
    ("THUSTR_4", THUSTR_4),
    ("THUSTR_5", THUSTR_5),
    ("THUSTR_6", THUSTR_6),
    ("THUSTR_7", THUSTR_7),
    ("THUSTR_8", THUSTR_8),
    ("THUSTR_9", THUSTR_9),
    ("THUSTR_10", THUSTR_10),
    ("THUSTR_11", THUSTR_11),
    ("THUSTR_12", THUSTR_12),
    ("THUSTR_13", THUSTR_13),
    ("THUSTR_14", THUSTR_14),
    ("THUSTR_15", THUSTR_15),
    ("THUSTR_16", THUSTR_16),
    ("THUSTR_17", THUSTR_17),
    ("THUSTR_18", THUSTR_18),
    ("THUSTR_19", THUSTR_19),
    ("THUSTR_20", THUSTR_20),
    ("THUSTR_21", THUSTR_21),
    ("THUSTR_22", THUSTR_22),
    ("THUSTR_23", THUSTR_23),
    ("THUSTR_24", THUSTR_24),
    ("THUSTR_25", THUSTR_25),
    ("THUSTR_26", THUSTR_26),
    ("THUSTR_27", THUSTR_27),
    ("THUSTR_28", THUSTR_28),
    ("THUSTR_29", THUSTR_29),
    ("THUSTR_30", THUSTR_30),
    ("THUSTR_31", THUSTR_31),
    ("THUSTR_32", THUSTR_32),
    ("AMSTR_FOLLOWON", AMSTR_FOLLOWON),
    ("AMSTR_FOLLOWOFF", AMSTR_FOLLOWOFF),
    ("AMSTR_GRIDON", AMSTR_GRIDON),
    ("AMSTR_GRIDOFF", AMSTR_GRIDOFF),
    ("AMSTR_MARKEDSPOT", AMSTR_MARKEDSPOT),
    ("AMSTR_MARKSCLEARED", AMSTR_MARKSCLEARED),
    ("STSTR_MUS", STSTR_MUS),
    ("STSTR_NOMUS", STSTR_NOMUS),
    ("STSTR_DQDON", STSTR_DQDON),
    ("STSTR_DQDOFF", STSTR_DQDOFF),
    ("STSTR_KFAADDED", STSTR_KFAADDED),
    ("STSTR_FAADDED", STSTR_FAADDED),
    ("STSTR_NCON", STSTR_NCON),
    ("STSTR_NCOFF", STSTR_NCOFF),
    ("STSTR_BEHOLD", STSTR_BEHOLD),
    ("STSTR_BEHOLDX", STSTR_BEHOLDX),
    ("STSTR_CHOPPERS", STSTR_CHOPPERS),
    ("STSTR_CLEV", STSTR_CLEV),
    ("E1TEXT", E1TEXT),
    ("E2TEXT", E2TEXT),
    ("E3TEXT", E3TEXT),
    ("E4TEXT", E4TEXT),
    ("C1TEXT", C1TEXT),
    ("C2TEXT", C2TEXT),
    ("C3TEXT", C3TEXT),
    ("C4TEXT", C4TEXT),
    ("C5TEXT", C5TEXT),
    ("C6TEXT", C6TEXT),
    ("P1TEXT", P1TEXT),
    ("P2TEXT", P2TEXT),
    ("P3TEXT", P3TEXT),
    ("P4TEXT", P4TEXT),
    ("P5TEXT", P5TEXT),
    ("P6TEXT", P6TEXT),
    ("T1TEXT", T1TEXT),
    ("T2TEXT", T2TEXT),
    ("T3TEXT", T3TEXT),
    ("T4TEXT", T4TEXT),
    ("T5TEXT", T5TEXT),
    ("T6TEXT", T6TEXT),
    ("CC_ZOMBIE", CC_ZOMBIE),
    ("CC_SHOTGUN", CC_SHOTGUN),
    ("CC_HEAVY", CC_HEAVY),
    ("CC_IMP", CC_IMP),
    ("CC_DEMON", CC_DEMON),
    ("CC_LOST", CC_LOST),
    ("CC_CACO", CC_CACO),
    ("CC_HELL", CC_HELL),
    ("CC_BARON", CC_BARON),
    ("CC_ARACH", CC_ARACH),
    ("CC_PAIN", CC_PAIN),
    ("CC_REVEN", CC_REVEN),
    ("CC_MANCU", CC_MANCU),
    ("CC_ARCH", CC_ARCH),
    ("CC_SPIDER", CC_SPIDER),
    ("CC_CYBER", CC_CYBER),
    ("CC_HERO", CC_HERO),
    ("BGFLATE1", BGFLATE1),
    ("BGFLATE2", BGFLATE2),
    ("BGFLATE3", BGFLATE3),
    ("BGFLATE4", BGFLATE4),
    ("BGFLAT06", BGFLAT06),
    ("BGFLAT11", BGFLAT11),
    ("BGFLAT20", BGFLAT20),
    ("BGFLAT30", BGFLAT30),
    ("BGFLAT15", BGFLAT15),
    ("BGFLAT31", BGFLAT31),
    ("BGCASTCALL", BGCASTCALL),
];
