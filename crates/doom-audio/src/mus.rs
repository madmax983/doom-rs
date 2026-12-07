//! MUS file format decoder.
//!
//! Parses Doom's proprietary `.mus` music format into a sequence of
//! [`MusEvent`] values with associated delta-tick timestamps.

use crate::AudioError;

// ---------------------------------------------------------------------------
// Magic bytes
// ---------------------------------------------------------------------------

const MUS_MAGIC: &[u8; 4] = b"MUS\x1a";

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Parsed MUS file header.
#[derive(Debug, Clone)]
pub struct MusHeader {
    /// Length of the score data in bytes.
    pub score_length: u16,
    /// Byte offset from the start of the file where the event stream begins.
    pub score_start: u16,
    /// Number of primary (melody) channels used.
    pub primary_channels: u16,
    /// Number of secondary (percussion) channels used.
    pub secondary_channels: u16,
    /// Number of instruments referenced in the file.
    pub instrument_count: u16,
}

/// A single decoded MUS event.
///
/// MUS is a compact, proprietary MIDI-like format created by DMX for Doom to save disk space and memory.
/// Unlike standard MIDI files which are stream-based, `doom-audio` decodes the entire MUS lump into an
/// array of `MusEvent`s. This enum represents a single musical action (like pressing a key or bending pitch).
///
/// ## Examples
/// ```
/// use doom_audio::mus::MusEvent;
/// // A note-on event for Middle C (note 60) on channel 0, with a velocity of 127.
/// let event = MusEvent::PlayNote {
///     channel: 0,
///     note: 60,
///     volume: Some(127),
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MusEvent {
    /// Note-off for `note` on `channel`.
    ReleaseNote {
        /// The MIDI channel (0-15).
        channel: u8,
        /// The MIDI note number (0-127).
        note: u8,
    },
    /// Note-on for `note` on `channel`, with optional velocity override.
    PlayNote {
        /// The MIDI channel (0-15).
        channel: u8,
        /// The MIDI note number (0-127).
        note: u8,
        /// The optional velocity (volume) of the note.
        volume: Option<u8>,
    },
    /// Pitch-wheel change on `channel`.
    PitchWheel {
        /// The MIDI channel (0-15).
        channel: u8,
        /// The pitch wheel value.
        value: u8,
    },
    /// System-level event on `channel`.
    SystemEvent {
        /// The MIDI channel (0-15).
        channel: u8,
        /// The system controller index.
        controller: u8,
    },
    /// Controller change on `channel`.
    Controller {
        /// The MIDI channel (0-15).
        channel: u8,
        /// The controller index to change.
        controller: u8,
        /// The new controller value.
        value: u8,
    },
    /// Measure (bar) boundary marker — no payload.
    MeasureEnd,
    /// End of score — parsing stops after this event.
    ScoreEnd,
}

/// A fully-parsed MUS score.
#[derive(Clone)]
pub struct MusScore {
    /// File header.
    pub header: MusHeader,
    /// Instrument patch numbers referenced by this score.
    pub instruments: Vec<u16>,
    /// Event stream: `(delta_ticks, event)`.
    ///
    /// `delta_ticks` is the number of ticks that should elapse *before* the
    /// corresponding event is played.  The first event always has a delta of 0.
    pub events: Vec<(u32, MusEvent)>,
}

impl MusScore {
    /// Parse a raw byte slice that contains a complete MUS file.
    ///
    /// # Errors
    /// Returns [`AudioError::InvalidMus`] if the data is too short, the magic
    /// bytes are wrong, or the event stream is truncated.
    pub fn parse(data: &[u8]) -> Result<Self, AudioError> {
        // ---------------------------------------------------------------
        // Validate magic + minimum header size
        // ---------------------------------------------------------------
        if data.len() < 16 {
            return Err(AudioError::InvalidMus("data too short for MUS header"));
        }
        if &data[0..4] != MUS_MAGIC {
            return Err(AudioError::InvalidMus("invalid MUS magic bytes"));
        }

        // ---------------------------------------------------------------
        // Read header fields (all u16 LE)
        // ---------------------------------------------------------------
        let read_u16 =
            |offset: usize| -> u16 { u16::from_le_bytes([data[offset], data[offset + 1]]) };

        let score_length = read_u16(4);
        let score_start = read_u16(6);
        let primary_channels = read_u16(8);
        let secondary_channels = read_u16(10);
        let instrument_count = read_u16(12);
        // bytes 14-15: padding, ignored

        let header = MusHeader {
            score_length,
            score_start,
            primary_channels,
            secondary_channels,
            instrument_count,
        };

        // ---------------------------------------------------------------
        // Read instrument list (instrument_count × u16 LE starting at byte 16)
        // ---------------------------------------------------------------
        let instruments_end = 16 + 2 * instrument_count as usize;
        if data.len() < instruments_end {
            return Err(AudioError::InvalidMus("data too short for instrument list"));
        }
        let instruments: Vec<u16> = (0..instrument_count as usize)
            .map(|i| read_u16(16 + 2 * i))
            .collect();

        // ---------------------------------------------------------------
        // Parse event stream starting at score_start
        // ---------------------------------------------------------------
        let start = score_start as usize;
        if data.len() < start {
            return Err(AudioError::InvalidMus(
                "score_start points past end of data",
            ));
        }

        let mut cursor = start;
        let mut events: Vec<(u32, MusEvent)> = Vec::new();
        let mut pending_delta: u32 = 0;

        loop {
            let event_byte = *data
                .get(cursor)
                .ok_or(AudioError::InvalidMus("unexpected end of event stream"))?;
            cursor += 1;

            let last_in_group = (event_byte & 0x80) != 0;
            let event_type = (event_byte >> 4) & 0x07;
            let channel = event_byte & 0x0F;

            let event = match event_type {
                // 0: Release note — 1 extra byte: note (bits 0-6)
                0 => {
                    let note_byte = *data
                        .get(cursor)
                        .ok_or(AudioError::InvalidMus("truncated release-note event"))?;
                    cursor += 1;
                    MusEvent::ReleaseNote {
                        channel,
                        note: note_byte & 0x7F,
                    }
                }

                // 1: Play note — 1 byte (bit7=has_volume, bits0-6=note) + optional volume
                1 => {
                    let note_byte = *data
                        .get(cursor)
                        .ok_or(AudioError::InvalidMus("truncated play-note event"))?;
                    cursor += 1;
                    let has_volume = (note_byte & 0x80) != 0;
                    let note = note_byte & 0x7F;
                    let volume = if has_volume {
                        let v = *data
                            .get(cursor)
                            .ok_or(AudioError::InvalidMus("truncated play-note volume"))?;
                        cursor += 1;
                        Some(v)
                    } else {
                        None
                    };
                    MusEvent::PlayNote {
                        channel,
                        note,
                        volume,
                    }
                }

                // 2: Pitch wheel — 1 extra byte
                2 => {
                    let value = *data
                        .get(cursor)
                        .ok_or(AudioError::InvalidMus("truncated pitch-wheel event"))?;
                    cursor += 1;
                    MusEvent::PitchWheel { channel, value }
                }

                // 3: System event — 1 extra byte
                3 => {
                    let controller = *data
                        .get(cursor)
                        .ok_or(AudioError::InvalidMus("truncated system event"))?;
                    cursor += 1;
                    MusEvent::SystemEvent {
                        channel,
                        controller,
                    }
                }

                // 4: Controller — 2 extra bytes
                4 => {
                    let controller = *data.get(cursor).ok_or(AudioError::InvalidMus(
                        "truncated controller event (controller)",
                    ))?;
                    cursor += 1;
                    let value = *data
                        .get(cursor)
                        .ok_or(AudioError::InvalidMus("truncated controller event (value)"))?;
                    cursor += 1;
                    MusEvent::Controller {
                        channel,
                        controller,
                        value,
                    }
                }

                // 5: Measure end — no extra bytes
                5 => MusEvent::MeasureEnd,

                // 6: Score end — no extra bytes; stop after recording this event
                6 => {
                    events.push((pending_delta, MusEvent::ScoreEnd));
                    break;
                }

                // 7: Unused — treat as a no-op measure-end for robustness
                _ => MusEvent::MeasureEnd,
            };

            events.push((pending_delta, event));

            // After each event, read optional delta-tick if this was the last
            // event in a group (bit 7 of the event byte was set).
            if last_in_group {
                // MUS delta times are stored MSB-first (MUS spec: repeatedly
                // `time = time * 128 + (byte & 127)` while the byte's high
                // bit is set). Reading them LSB-first — as this code used to —
                // silently corrupts every delta >= 128 ticks (~0.9 s): a
                // 200-tick pause decoded as 9,217 ticks.
                let mut delta: u64 = 0;
                let mut nbytes: usize = 0;
                loop {
                    let b = *data
                        .get(cursor)
                        .ok_or(AudioError::InvalidMus("truncated delta-time"))?;
                    cursor += 1;
                    nbytes += 1;
                    if nbytes > 5 {
                        return Err(AudioError::InvalidMus("delta-time overflow"));
                    }
                    delta = (delta << 7) | u64::from(b & 0x7F);
                    if delta > u64::from(u32::MAX) {
                        return Err(AudioError::InvalidMus("delta-time overflow"));
                    }
                    if (b & 0x80) == 0 {
                        break;
                    }
                }
                pending_delta = delta as u32;
            } else {
                pending_delta = 0;
            }
        }

        Ok(Self {
            header,
            instruments,
            events,
        })
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Build the 16-byte fixed MUS header with given `score_start` and
    /// `instrument_count` (no instrument list entries).
    fn make_header(score_start: u16, instrument_count: u16) -> Vec<u8> {
        let mut h = Vec::with_capacity(16);
        h.extend_from_slice(b"MUS\x1a");
        h.extend_from_slice(&0u16.to_le_bytes()); // score_length (don't care)
        h.extend_from_slice(&score_start.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes()); // primary_channels
        h.extend_from_slice(&0u16.to_le_bytes()); // secondary_channels
        h.extend_from_slice(&instrument_count.to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes()); // padding
        h
    }

    #[test]
    fn mus_wrong_magic_errors() {
        let result = MusScore::parse(b"BAD!");
        assert!(result.is_err(), "wrong magic should be an error");
    }

    #[test]
    fn mus_parse_minimal_score() {
        // Header with score_start=16 (right after header) and no instruments.
        let mut data = make_header(16, 0);
        // Score-end event: type=6, channel=0, not-last-in-group → 0x60
        data.push(0x60);

        let score = MusScore::parse(&data).expect("minimal score should parse");
        assert_eq!(score.instruments.len(), 0);
        assert_eq!(score.events.len(), 1);
        assert_eq!(score.events[0].1, MusEvent::ScoreEnd);
    }

    #[test]
    fn mus_play_note_with_volume() {
        let mut data = make_header(16, 0);
        // Play-note event: type=1, channel=1, last_in_group=1 → 0x91
        data.push(0x91);
        // Note byte: has_volume=1 (bit7), note=0x45=69 → 0xC5
        data.push(0xC5);
        // Volume byte: 0x7F = 127
        data.push(0x7F);
        // Delta-time: single byte 0x00 (high bit clear → done, value 0)
        data.push(0x00);
        // Score-end to terminate
        data.push(0x60);

        let score = MusScore::parse(&data).expect("play-note score should parse");
        assert!(score.events.len() >= 2);
        let (delta, ref event) = score.events[0];
        // pending_delta before this event is 0 (it's the very first)
        assert_eq!(delta, 0);
        assert_eq!(
            *event,
            MusEvent::PlayNote {
                channel: 1,
                note: 69,
                volume: Some(127)
            }
        );
    }

    /// Build a score whose single `PlayNote` is followed by the given raw
    /// delta bytes, then `ScoreEnd`. Returns the delta attached to `ScoreEnd`.
    fn delta_of(bytes: &[u8]) -> u32 {
        let mut data = make_header(16, 0);
        data.push(0x90); // PlayNote ch0, last-in-group
        data.push(0x3C); // note 60, no volume byte
        data.extend_from_slice(bytes);
        data.push(0x60); // ScoreEnd
        let score = MusScore::parse(&data).expect("score should parse");
        assert_eq!(score.events.len(), 2);
        score.events[1].0
    }

    #[test]
    fn mus_delta_multibyte_is_msb_first() {
        // Spec encoding: time = time*128 + (byte & 127) per byte.
        // 200 = 1*128 + 72 -> bytes [0x81, 0x48]. The old LSB-first reader
        // returned 1 + 72*128 = 9217 for this.
        assert_eq!(delta_of(&[0x81, 0x48]), 200);
        // 128 = 1*128 + 0 -> [0x81, 0x00]. Old reader returned 1.
        assert_eq!(delta_of(&[0x81, 0x00]), 128);
        // 16384 = ((1*128) + 0)*128 + 0 -> [0x81, 0x80, 0x00].
        assert_eq!(delta_of(&[0x81, 0x80, 0x00]), 16_384);
        // Single-byte deltas are unchanged.
        assert_eq!(delta_of(&[0x7F]), 127);
        assert_eq!(delta_of(&[0x00]), 0);
    }

    #[test]
    fn mus_release_note() {
        let mut data = make_header(16, 0);
        // Release-note event: type=0, channel=0, last_in_group=0 → 0x00
        data.push(0x00);
        // Note byte: 0x3C = 60
        data.push(0x3C);
        // Score-end (not-last-in-group) to terminate
        data.push(0x60);

        let score = MusScore::parse(&data).expect("release-note score should parse");
        assert!(score.events.len() >= 2);
        assert_eq!(
            score.events[0].1,
            MusEvent::ReleaseNote {
                channel: 0,
                note: 60
            }
        );
    }
}
