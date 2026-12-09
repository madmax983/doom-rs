//! Map object kinds.
//!
//! The `mobj_kind` module defines the enumeration of all possible dynamic map objects (`MobjKind`) that can exist in the Doom game world. These are the actors that populate the map, ranging from players and monsters to projectiles and powerups.
//!
//! ## Serialization
//! Note that `MobjKind` uses a stable `repr(u16)` definition for demo compatibility and network serialization. Changing these values will break demo playback and savefiles.

/// Species / type of a map object.
///
/// Represents the distinct class of an actor within the map.
/// Every dynamic entity in the game loop has an associated `MobjKind`, which determines its behavior, sprites, health, and interactions.
///
/// Values are vanilla `mobjtype_t` numbers (`info.h`), so a `DeHackEd` `Thing N`
/// section patches `MobjKind` `N - 1`. They are also stable (`repr u16`) for
/// wire serialization and savegames.
///
/// ## Examples
/// ```
/// use doom_types::mobj_kind::MobjKind;
///
/// let monster = MobjKind::Imp;
/// assert_eq!(monster as u16, 11); // MT_TROOP
/// assert_eq!(MobjKind::COUNT, 137);
/// ```
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, strum_macros::FromRepr, strum_macros::EnumIter,
)]
#[repr(u16)]
pub enum MobjKind {
    /// The human-controlled space marine.
    ///
    /// The player is the primary agent in the world, capable of picking up items, firing weapons, and interacting with the environment.
    ///
    /// `MT_PLAYER`.
    Player = 0,
    /// Zombie man.
    ///
    /// The weakest enemy in the game. A former human soldier armed with a basic rifle.
    ///
    /// `MT_POSSESSED`, `DoomEd` 3004.
    Trooper = 1,
    /// Shotgun guy.
    ///
    /// A former human sergeant armed with a deadly shotgun. Highly dangerous at close range.
    ///
    /// `MT_SHOTGUY`, `DoomEd` 9.
    Sergeant = 2,
    /// Arch-Vile.
    ///
    /// A fast, highly dangerous spellcaster that summons explosive pillars of fire and resurrects dead monsters.
    ///
    /// `MT_VILE`, `DoomEd` 64.
    ArchVile = 3,
    /// Arch-Vile fire.
    ///
    /// The devastating, tracking pillar of flame summoned by the Arch-Vile before its blast attack lands.
    ///
    /// `MT_FIRE`.
    VileFire = 4,
    /// Revenant.
    ///
    /// A tall, screaming skeleton equipped with shoulder-mounted rocket launchers that fire homing missiles.
    ///
    /// `MT_UNDEAD`, `DoomEd` 66.
    Revenant = 5,
    /// Revenant tracer missile.
    ///
    /// The screaming, smoke-trailing rocket fired by the Revenant. Often homes in on its target.
    ///
    /// `MT_TRACER`.
    Tracer = 6,
    /// Smoke trail.
    ///
    /// The trailing smoke left behind by flying rockets.
    ///
    /// `MT_SMOKE`.
    SmokeTrail = 7,
    /// Mancubus.
    ///
    /// A massive, sluggish demon with dual flamethrower arms that shoot wide-spread fireballs.
    ///
    /// `MT_FATSO`, `DoomEd` 67.
    Mancubus = 8,
    /// Mancubus fireball.
    ///
    /// Large, wide-spreading fireballs fired in volleys by the Mancubus.
    ///
    /// `MT_FATSHOT`.
    FatShot = 9,
    /// Chaingunner (Heavy Weapon Dude).
    ///
    /// Doom II former commando (`MT_CHAINGUY`, `DoomEd` 65) who fires a sustained
    /// chaingun burst, re-checking line of sight between shots (`A_CPosRefire`).
    ///
    /// `MT_CHAINGUY`, `DoomEd` 65.
    Chaingunner = 10,
    /// Imp.
    ///
    /// A common, brown humanoid demon that throws fireballs and slashes at close range.
    ///
    /// `MT_TROOP`, `DoomEd` 3001.
    Imp = 11,
    /// Demon (Pinky).
    ///
    /// A fast, pink demonic beast that relies entirely on a biting melee attack.
    ///
    /// `MT_SERGEANT`, `DoomEd` 3002.
    Demon = 12,
    /// Spectre.
    ///
    /// A partially invisible variant of the Demon (Pinky), making it harder to spot in low-light conditions.
    ///
    /// `MT_SHADOWS`, `DoomEd` 58.
    Spectre = 13,
    /// Cacodemon.
    ///
    /// A large, floating red spherical demon that spits lightning balls. Iconic and resilient.
    ///
    /// `MT_HEAD`, `DoomEd` 3005.
    Cacodemon = 14,
    /// Baron of Hell.
    ///
    /// A tough, muscular minotaur-like demon that hurls green plasma fireballs. Found at the end of Knee-Deep in the Dead.
    ///
    /// `MT_BRUISER`, `DoomEd` 3003.
    BaronOfHell = 15,
    /// Baron fireball.
    ///
    /// The green, comet-like plasma projectile hurled by both Barons of Hell and Hell Knights.
    ///
    /// `MT_BRUISERSHOT`.
    BaronBall = 16,
    /// Hell Knight.
    ///
    /// A slightly weaker, pale-skinned variant of the Baron of Hell introduced in Doom II.
    ///
    /// `MT_KNIGHT`, `DoomEd` 69.
    HellKnight = 17,
    /// Lost Soul.
    ///
    /// A flying, flaming skull that charges rapidly at its target. Often spat out by Pain Elementals.
    ///
    /// `MT_SKULL`, `DoomEd` 3006.
    LostSoul = 18,
    /// Spider Mastermind.
    ///
    /// The colossal boss of the original Doom, riding a mechanical chassis equipped with a devastating chaingun.
    ///
    /// `MT_SPIDER`, `DoomEd` 7.
    SpiderMastermind = 19,
    /// Arachnotron.
    ///
    /// A cybernetic spider-like demon armed with a rapid-fire plasma cannon.
    ///
    /// `MT_BABY`, `DoomEd` 68.
    Arachnotron = 20,
    /// Cyberdemon.
    ///
    /// A towering, cybernetic minotaur with a rocket launcher replacing its right arm. The ultimate brute-force boss.
    ///
    /// `MT_CYBORG`, `DoomEd` 16.
    Cyberdemon = 21,
    /// Pain Elemental.
    ///
    /// A brownish, floating flesh-orb that continuously spawns Lost Souls instead of attacking directly.
    ///
    /// `MT_PAIN`, `DoomEd` 71.
    PainElemental = 22,
    /// Wolfenstein SS.
    ///
    /// A blue-clad Nazi soldier from Wolfenstein 3D, appearing only in secret levels.
    ///
    /// `MT_WOLFSS`, `DoomEd` 84.
    WolfSS = 23,
    /// Commander Keen.
    ///
    /// An easter egg character hanging from a noose. Shooting him usually opens a secret exit.
    ///
    /// `MT_KEEN`, `DoomEd` 72.
    CommanderKeen = 24,
    /// Boss brain.
    ///
    /// The true final boss of Doom II—John Romero's head on a stick, hidden behind the Icon of Sin's wall texture.
    ///
    /// `MT_BOSSBRAIN`, `DoomEd` 88.
    BossBrain = 25,
    /// Icon of Sin cube shooter (`MT_BOSSSPIT`, `DoomEd` 89).
    ///
    /// An invisible thing behind the Icon of Sin's face that wakes up when it
    /// sees the player (`A_BrainAwake`) and then spits spawn cubes
    /// (`A_BrainSpit`) at the boss targets in turn.
    ///
    /// `MT_BOSSSPIT`, `DoomEd` 89.
    BossSpit = 26,
    /// Icon of Sin spawn spot (`MT_BOSSTARGET`, `DoomEd` 87).
    ///
    /// Invisible marker with no states; the spawn cubes fly to these and
    /// teleport in a random monster.
    ///
    /// `MT_BOSSTARGET`, `DoomEd` 87.
    BossTarget = 27,
    /// Boss spawn cube.
    ///
    /// The cubic projectile launched by the Icon of Sin, which travels to a target location and materializes into a random demon.
    ///
    /// `MT_SPAWNSHOT`.
    BossCube = 28,
    /// Spawn fire.
    ///
    /// The green flame and fog effect created when a monster teleports into the level.
    ///
    /// `MT_SPAWNFIRE`.
    SpawnFire = 29,
    /// Exploding barrel.
    ///
    /// A volatile container of toxic waste that detonates violently when shot, damaging everything nearby.
    ///
    /// `MT_BARREL`, `DoomEd` 2035.
    Barrel = 30,
    /// Imp fireball.
    ///
    /// The standard, slow-moving projectile thrown by Imps.
    ///
    /// `MT_TROOPSHOT`.
    ImpFireball = 31,
    /// Cacodemon lightning ball.
    ///
    /// The crackling, highly damaging spherical projectile spat by Cacodemons.
    ///
    /// `MT_HEADSHOT`.
    CacoFireball = 32,
    /// Rocket projectile.
    ///
    /// A deadly explosive fired by the player's Rocket Launcher or the Cyberdemon.
    ///
    /// `MT_ROCKET`.
    Rocket = 33,
    /// Plasma ball projectile.
    ///
    /// A fast-moving blue energy sphere fired by the Plasma Rifle or Arachnotrons.
    ///
    /// `MT_PLASMA`.
    PlasmaBall = 34,
    /// BFG ball projectile.
    ///
    /// The massive, slow-moving green orb of annihilation fired by the BFG 9000.
    ///
    /// `MT_BFG`.
    BfgBall = 35,
    /// Arachnotron plasma projectile.
    ///
    /// The distinct yellow/green plasma volley fired by the Arachnotron.
    ///
    /// `MT_ARACHPLAZ`.
    ArachPlaz = 36,
    /// Bullet puff.
    ///
    /// The visual spark and smoke effect spawned when a hitscan weapon strikes a wall.
    ///
    /// `MT_PUFF`.
    BulletPuff = 37,
    /// Blood splatter.
    ///
    /// The visual effect spawned when a hitscan weapon strikes a bleadable target (like a monster).
    ///
    /// `MT_BLOOD`.
    Blood = 38,
    /// Teleport fog.
    ///
    /// `MT_TFOG`.
    TeleportFog = 39,
    /// Item respawn fog.
    ///
    /// `MT_IFOG`.
    ItemFog = 40,
    /// Teleport destination marker.
    ///
    /// `MT_TELEPORTMAN`, `DoomEd` 14.
    TeleportDest = 41,
    /// BFG invisible tracers.
    ///
    /// Invisible "rays" spawned from the player shortly after the main BFG ball detonates, dealing massive secondary damage.
    ///
    /// `MT_EXTRABFG`.
    BfgExtra = 42,
    /// Green armor.
    ///
    /// A standard security vest that provides 100% armor and absorbs 1/3 of incoming damage.
    ///
    /// `MT_MISC0`, `DoomEd` 2018.
    GreenArmor = 43,
    /// Blue armor.
    ///
    /// Heavy combat armor that provides 200% armor and absorbs 1/2 of incoming damage.
    ///
    /// `MT_MISC1`, `DoomEd` 2019.
    BlueArmor = 44,
    /// Health bonus.
    ///
    /// A glowing blue vial that grants 1% health, even pushing the player beyond the normal 100% cap.
    ///
    /// `MT_MISC2`, `DoomEd` 2014.
    HealthBonus = 45,
    /// Armor bonus.
    ///
    /// A glowing green helmet that grants 1% armor, even pushing the player beyond the normal 100% cap.
    ///
    /// `MT_MISC3`, `DoomEd` 2015.
    ArmorBonus = 46,
    /// Blue keycard.
    ///
    /// Grants access to tech-base doors with blue security panels.
    ///
    /// `MT_MISC4`, `DoomEd` 5.
    BlueCard = 47,
    /// Red keycard.
    ///
    /// Grants access to tech-base doors with red security panels.
    ///
    /// `MT_MISC5`, `DoomEd` 13.
    RedCard = 48,
    /// Yellow keycard.
    ///
    /// Grants access to tech-base doors with yellow security panels.
    ///
    /// `MT_MISC6`, `DoomEd` 6.
    YellowCard = 49,
    /// Yellow skull key.
    ///
    /// Grants access to demonic or hellish doors requiring a yellow insignia.
    ///
    /// `MT_MISC7`, `DoomEd` 39.
    YellowSkull = 50,
    /// Red skull key.
    ///
    /// Grants access to demonic or hellish doors requiring a red insignia.
    ///
    /// `MT_MISC8`, `DoomEd` 38.
    RedSkull = 51,
    /// Blue skull key.
    ///
    /// Grants access to demonic or hellish doors requiring a blue insignia.
    ///
    /// `MT_MISC9`, `DoomEd` 40.
    BlueSkull = 52,
    /// Stimpack.
    ///
    /// A small medical kit that restores 10% health (up to 100%).
    ///
    /// `MT_MISC10`, `DoomEd` 2011.
    Stimpack = 53,
    /// Medikit.
    ///
    /// A large medical kit that restores 25% health (up to 100%).
    ///
    /// `MT_MISC11`, `DoomEd` 2012.
    Medikit = 54,
    /// Soulsphere.
    ///
    /// A swirling blue orb, sometimes called a Supercharge, that grants 100% health (up to a max of 200%).
    ///
    /// `MT_MISC12`, `DoomEd` 2013.
    Soulsphere = 55,
    /// Invulnerability sphere.
    ///
    /// A green demonic artifact that grants total immunity to all damage (except telefragging) and inverts the screen colors.
    ///
    /// `MT_INV`, `DoomEd` 2022.
    InvulnerabilitySphere = 56,
    /// Berserk pack.
    ///
    /// A black medical box that fully heals the player and imbues their fists with tremendous, bone-crushing strength.
    ///
    /// `MT_MISC13`, `DoomEd` 2023.
    Berserk = 57,
    /// Blur sphere.
    ///
    /// A red orb that grants partial invisibility, causing enemy projectiles to fire wildly off-target.
    ///
    /// `MT_INS`, `DoomEd` 2024.
    BlurSphere = 58,
    /// Radiation shielding suit.
    ///
    /// A green hazmat suit that temporarily protects the player from damaging floor hazards like slime and lava.
    ///
    /// `MT_MISC14`, `DoomEd` 2025.
    RadSuit = 59,
    /// Computer area map.
    ///
    /// A device that reveals the entire level layout on the automap, including hidden areas.
    ///
    /// `MT_MISC15`, `DoomEd` 2026.
    Allmap = 60,
    /// Light amplification visor.
    ///
    /// High-tech goggles that temporarily illuminate the entire map to maximum brightness.
    ///
    /// `MT_MISC16`, `DoomEd` 2045.
    Infrared = 61,
    /// Megasphere.
    ///
    /// A powerful brown artifact that maximizes the player's resilience, granting 200% health and 200% armor.
    ///
    /// `MT_MEGA`, `DoomEd` 83.
    Megasphere = 62,
    /// Clip ammo pickup.
    ///
    /// Provides 10 bullets for the Pistol and Chaingun.
    ///
    /// `MT_CLIP`, `DoomEd` 2007.
    Clip = 63,
    /// Box of bullets ammo pickup.
    ///
    /// A large ammunition container providing 50 bullets.
    ///
    /// `MT_MISC17`, `DoomEd` 2048.
    ClipBox = 64,
    /// Rocket ammo pickup.
    ///
    /// Provides 1 explosive rocket.
    ///
    /// `MT_MISC18`, `DoomEd` 2010.
    RocketAmmo = 65,
    /// Box of rockets ammo pickup.
    ///
    /// A large crate providing 5 rockets.
    ///
    /// `MT_MISC19`, `DoomEd` 2046.
    RocketBox = 66,
    /// Cell ammo pickup.
    ///
    /// Provides 20 energy cells for the Plasma Rifle and BFG.
    ///
    /// `MT_MISC20`, `DoomEd` 2047.
    Cell = 67,
    /// Cell pack ammo pickup.
    ///
    /// A bulk battery providing 100 energy cells.
    ///
    /// `MT_MISC21`, `DoomEd` 17.
    CellPack = 68,
    /// Shell ammo pickup.
    ///
    /// Provides 4 shotgun shells.
    ///
    /// `MT_MISC22`, `DoomEd` 2008.
    Shell = 69,
    /// Box of shells ammo pickup.
    ///
    /// A large container providing 20 shotgun shells.
    ///
    /// `MT_MISC23`, `DoomEd` 2049.
    ShellBox = 70,
    /// Backpack.
    ///
    /// A tactical supply pack that permanently doubles the maximum carrying capacity for all ammo types and provides a small amount of each.
    ///
    /// `MT_MISC24`, `DoomEd` 8.
    Backpack = 71,
    /// BFG 9000 pickup.
    ///
    /// The ultimate weapon. "Big Fucking Gun." Vaporizes entire rooms of enemies.
    ///
    /// `MT_MISC25`, `DoomEd` 2006.
    BfgPickup = 72,
    /// Chaingun pickup.
    ///
    /// A rapid-fire hitscan weapon. Excellent for stunning enemies.
    ///
    /// `MT_CHAINGUN`, `DoomEd` 2002.
    Chaingun = 73,
    /// Chainsaw pickup.
    ///
    /// "The Great Communicator." A melee weapon that deals rapid damage and locks demons in pain states.
    ///
    /// `MT_MISC26`, `DoomEd` 2005.
    Chainsaw = 74,
    /// Rocket launcher pickup.
    ///
    /// A heavy weapon firing explosive ordnance. Use with caution in tight spaces.
    ///
    /// `MT_MISC27`, `DoomEd` 2003.
    RocketLauncher = 75,
    /// Plasma rifle pickup.
    ///
    /// A high-tech energy weapon that unleashes a torrent of blue plasma.
    ///
    /// `MT_MISC28`, `DoomEd` 2004.
    PlasmaRifle = 76,
    /// Shotgun pickup.
    ///
    /// The reliable pump-action workhorse of the Doom marine's arsenal.
    ///
    /// `MT_SHOTGUN`, `DoomEd` 2001.
    Shotgun = 77,
    /// Super shotgun pickup.
    ///
    /// A sawed-off, double-barreled harbinger of point-blank destruction.
    ///
    /// `MT_SUPERSHOTGUN`, `DoomEd` 82.
    SuperShotgun = 78,
    /// Tech lamp.
    ///
    /// A tall, glowing technological light source that blocks movement.
    ///
    /// `MT_MISC29`, `DoomEd` 85.
    TechLamp = 79,
    /// Short tech lamp.
    ///
    /// A shorter, wider variant of the standard tech lamp.
    ///
    /// `MT_MISC30`, `DoomEd` 86.
    TechLamp2 = 80,
    /// Decorative column.
    ///
    /// A tall, solid obstacle often used for aesthetic detailing or cover.
    ///
    /// `MT_MISC31`, `DoomEd` 2028.
    Column = 81,
    /// Tall green column.
    ///
    /// `MT_MISC32`, `DoomEd` 30.
    TallGreenColumn = 82,
    /// Short green column.
    ///
    /// `MT_MISC33`, `DoomEd` 31.
    ShortGreenColumn = 83,
    /// Tall red column.
    ///
    /// `MT_MISC34`, `DoomEd` 32.
    TallRedColumn = 84,
    /// Short red column.
    ///
    /// `MT_MISC35`, `DoomEd` 33.
    ShortRedColumn = 85,
    /// Short red column with a skull.
    ///
    /// `MT_MISC36`, `DoomEd` 37.
    SkullColumn = 86,
    /// Short green column with a beating heart.
    ///
    /// `MT_MISC37`, `DoomEd` 36.
    HeartColumn = 87,
    /// Evil eye.
    ///
    /// `MT_MISC38`, `DoomEd` 41.
    EvilEye = 88,
    /// Floating skull rock.
    ///
    /// `MT_MISC39`, `DoomEd` 42.
    FloatingSkull = 89,
    /// Burnt tree.
    ///
    /// `MT_MISC40`, `DoomEd` 43.
    TorchTree = 90,
    /// Tall blue firestick.
    ///
    /// `MT_MISC41`, `DoomEd` 44.
    BlueTorch = 91,
    /// Tall green firestick.
    ///
    /// `MT_MISC42`, `DoomEd` 45.
    GreenTorch = 92,
    /// Tall red firestick.
    ///
    /// `MT_MISC43`, `DoomEd` 46.
    RedTorch = 93,
    /// Short blue firestick.
    ///
    /// `MT_MISC44`, `DoomEd` 55.
    ShortBlueTorch = 94,
    /// Short green firestick.
    ///
    /// `MT_MISC45`, `DoomEd` 56.
    ShortGreenTorch = 95,
    /// Short red firestick.
    ///
    /// `MT_MISC46`, `DoomEd` 57.
    ShortRedTorch = 96,
    /// Brown stump (stalagmite).
    ///
    /// `MT_MISC47`, `DoomEd` 47.
    Stalagtite = 97,
    /// Tall techno column.
    ///
    /// `MT_MISC48`, `DoomEd` 48.
    TechPillar = 98,
    /// Candle.
    ///
    /// `MT_MISC49`, `DoomEd` 34.
    Candle = 99,
    /// Candelabra.
    ///
    /// `MT_MISC50`, `DoomEd` 35.
    Candelabra = 100,
    /// Hanging twitching victim (solid).
    ///
    /// `MT_MISC51`, `DoomEd` 49.
    HangingVictimTwitching = 101,
    /// Hanging victim, arms out (solid).
    ///
    /// `MT_MISC52`, `DoomEd` 50.
    HangingVictimArmsOut = 102,
    /// Hanging one-legged victim (solid).
    ///
    /// `MT_MISC53`, `DoomEd` 51.
    HangingVictimOneLegged = 103,
    /// Hanging pair of legs (solid).
    ///
    /// `MT_MISC54`, `DoomEd` 52.
    HangingPairOfLegs = 104,
    /// Hanging leg (solid).
    ///
    /// `MT_MISC55`, `DoomEd` 53.
    HangingLeg = 105,
    /// Hanging victim, arms out (non-solid).
    ///
    /// `MT_MISC56`, `DoomEd` 59.
    HangingVictimArmsOutNonSolid = 106,
    /// Hanging pair of legs (non-solid).
    ///
    /// `MT_MISC57`, `DoomEd` 60.
    HangingPairOfLegsNonSolid = 107,
    /// Hanging one-legged victim (non-solid).
    ///
    /// `MT_MISC58`, `DoomEd` 61.
    HangingVictimOneLeggedNonSolid = 108,
    /// Hanging leg (non-solid).
    ///
    /// `MT_MISC59`, `DoomEd` 62.
    HangingLegNonSolid = 109,
    /// Hanging twitching victim (non-solid).
    ///
    /// `MT_MISC60`, `DoomEd` 63.
    HangingVictimTwitchingNonSolid = 110,
    /// Dead cacodemon.
    ///
    /// `MT_MISC61`, `DoomEd` 22.
    DeadCacodemon = 111,
    /// Dead player.
    ///
    /// `MT_MISC62`, `DoomEd` 15.
    DeadPlayer = 112,
    /// Dead former human.
    ///
    /// `MT_MISC63`, `DoomEd` 18.
    DeadTrooper = 113,
    /// Dead demon.
    ///
    /// `MT_MISC64`, `DoomEd` 21.
    DeadDemon = 114,
    /// Dead lost soul (invisible).
    ///
    /// `MT_MISC65`, `DoomEd` 23.
    DeadLostSoul = 115,
    /// Dead imp.
    ///
    /// `MT_MISC66`, `DoomEd` 20.
    DeadImp = 116,
    /// Dead former sergeant.
    ///
    /// `MT_MISC67`, `DoomEd` 19.
    DeadSergeant = 117,
    /// Bloody mess.
    ///
    /// `MT_MISC68`, `DoomEd` 10.
    GibbedPlayer = 118,
    /// Bloody mess (second type).
    ///
    /// `MT_MISC69`, `DoomEd` 12.
    GibbedPlayer2 = 119,
    /// Five skulls shish kebab.
    ///
    /// `MT_MISC70`, `DoomEd` 28.
    HeadsOnStick = 120,
    /// Pool of blood and guts.
    ///
    /// `MT_MISC71`, `DoomEd` 24.
    PoolOfBloodAndGuts = 121,
    /// Skull on a pole.
    ///
    /// `MT_MISC72`, `DoomEd` 27.
    HeadOnStick = 122,
    /// Pile of skulls and candles.
    ///
    /// `MT_MISC73`, `DoomEd` 29.
    HeadCandles = 123,
    /// Impaled human.
    ///
    /// `MT_MISC74`, `DoomEd` 25.
    ImpaledBody = 124,
    /// Twitching impaled human.
    ///
    /// `MT_MISC75`, `DoomEd` 26.
    ImpaledBodyTwitching = 125,
    /// Big tree.
    ///
    /// `MT_MISC76`, `DoomEd` 54.
    BigTree = 126,
    /// Burning barrel.
    ///
    /// `MT_MISC77`, `DoomEd` 70.
    BurningBarrel = 127,
    /// Hanging victim, guts removed.
    ///
    /// `MT_MISC78`, `DoomEd` 73.
    HangingNoGuts = 128,
    /// Hanging victim, guts and brain removed.
    ///
    /// `MT_MISC79`, `DoomEd` 74.
    HangingNoBrain = 129,
    /// Hanging torso, looking down.
    ///
    /// `MT_MISC80`, `DoomEd` 75.
    HangingTorsoLookingDown = 130,
    /// Hanging torso, open skull.
    ///
    /// `MT_MISC81`, `DoomEd` 76.
    HangingTorsoOpenSkull = 131,
    /// Hanging torso, looking up.
    ///
    /// `MT_MISC82`, `DoomEd` 77.
    HangingTorsoLookingUp = 132,
    /// Hanging torso, brain removed.
    ///
    /// `MT_MISC83`, `DoomEd` 78.
    HangingTorsoNoBrain = 133,
    /// Pool of blood.
    ///
    /// `MT_MISC84`, `DoomEd` 79.
    PoolOfBlood = 134,
    /// Pool of blood (second type).
    ///
    /// `MT_MISC85`, `DoomEd` 80.
    PoolOfBlood2 = 135,
    /// Pool of brains.
    ///
    /// `MT_MISC86`, `DoomEd` 81.
    PoolOfBrains = 136,
}

impl MobjKind {
    /// Number of vanilla map object types (`NUMMOBJTYPES`).
    pub const COUNT: usize = 137;
}
