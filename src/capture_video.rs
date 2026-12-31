// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-28        *
// ***************************************************
//! Encodage MP4 H.264 d'une suite d'images RGBA 1920×1080 à 24 i/s.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use image::RgbaImage;
use mp4::{AvcConfig, Bytes, FourCC, MediaConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig};
use openh264::OpenH264API;
use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, RateControlMode};
use openh264::formats::{RgbaSliceU8, YUVBuffer};

const FPS: u32 = 24;
const TIMESCALE: u32 = 24_000;
const SAMPLE_DURATION: u32 = TIMESCALE / FPS;

pub struct Mp4Recorder {
    writer: Mp4Writer<BufWriter<File>>,
    encoder: Encoder,
    track_ready: bool,
    frame_index: u64,
    width: u16,
    height: u16,
}

impl Mp4Recorder {
    pub fn create(path: &Path, width: u32, height: u32) -> Result<Self, String> {
        if width % 2 != 0 || height % 2 != 0 {
            return Err("La vidéo exige une largeur et une hauteur paires.".into());
        }
        let file = File::create(path).map_err(|e| format!("Création MP4 : {e}"))?;
        let config = Mp4Config {
            major_brand: fourcc("isom"),
            minor_version: 512,
            compatible_brands: vec![fourcc("isom"), fourcc("iso2"), fourcc("avc1"), fourcc("mp41")],
            timescale: TIMESCALE,
        };
        let writer = Mp4Writer::write_start(BufWriter::new(file), &config)
            .map_err(|e| format!("En-tête MP4 : {e}"))?;
        let enc_cfg = EncoderConfig::new()
            .debug(false)
            .rate_control_mode(RateControlMode::Bitrate)
            .bitrate(BitRate::from_bps(12_000_000))
            .max_frame_rate(FrameRate::from_hz(FPS as f32))
            .skip_frames(false);
        let encoder = Encoder::with_api_config(OpenH264API::from_source(), enc_cfg)
            .map_err(|e| format!("Encodeur H.264 : {e}"))?;
        Ok(Self {
            writer,
            encoder,
            track_ready: false,
            frame_index: 0,
            width: width as u16,
            height: height as u16,
        })
    }

    pub fn push(&mut self, image: &RgbaImage) -> Result<(), String> {
        if image.width() != u32::from(self.width) || image.height() != u32::from(self.height) {
            return Err("Image vidéo de taille inattendue.".into());
        }
        let rgba = RgbaSliceU8::new(
            image.as_raw(),
            (image.width() as usize, image.height() as usize),
        );
        let yuv = YUVBuffer::from_rgba8_source(rgba);
        let bitstream = self
            .encoder
            .encode(&yuv)
            .map_err(|e| format!("Encodage H.264 : {e}"))?;

        let mut sps = None;
        let mut pps = None;
        let mut sample = Vec::new();
        let mut sync = false;
        for layer_i in 0..bitstream.num_layers() {
            let Some(layer) = bitstream.layer(layer_i) else {
                continue;
            };
            for i in 0..layer.nal_count() {
                let Some(nal) = layer.nal_unit(i) else {
                    continue;
                };
                let payload = strip_start_code(nal);
                if payload.is_empty() {
                    continue;
                }
                match payload[0] & 0x1f {
                    7 => sps = Some(payload.to_vec()),
                    8 => pps = Some(payload.to_vec()),
                    5 => sync = true,
                    _ => {}
                }
                if matches!(payload[0] & 0x1f, 7 | 8) {
                    continue;
                }
                sample.extend_from_slice(&(payload.len() as u32).to_be_bytes());
                sample.extend_from_slice(payload);
            }
        }

        if !self.track_ready {
            let (Some(sps), Some(pps)) = (sps, pps) else {
                return Err("L'encodeur n'a pas fourni SPS/PPS.".into());
            };
            let track = TrackConfig {
                track_type: mp4::TrackType::Video,
                timescale: TIMESCALE,
                language: "und".into(),
                media_conf: MediaConfig::AvcConfig(AvcConfig {
                    width: self.width,
                    height: self.height,
                    seq_param_set: sps,
                    pic_param_set: pps,
                }),
            };
            self.writer
                .add_track(&track)
                .map_err(|e| format!("Piste MP4 : {e}"))?;
            self.track_ready = true;
        }

        if sample.is_empty() {
            return Ok(());
        }
        let start = self.frame_index * u64::from(SAMPLE_DURATION);
        self.writer
            .write_sample(
                1,
                &Mp4Sample {
                    start_time: start,
                    duration: SAMPLE_DURATION,
                    rendering_offset: 0,
                    is_sync: sync || self.frame_index == 0,
                    bytes: Bytes::from(sample),
                },
            )
            .map_err(|e| format!("Échantillon MP4 : {e}"))?;
        self.frame_index += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<u64, String> {
        self.writer
            .write_end()
            .map_err(|e| format!("Fermeture MP4 : {e}"))?;
        Ok(self.frame_index)
    }
}

fn fourcc(text: &str) -> FourCC {
    text.parse().expect("FourCC")
}

fn strip_start_code(nal: &[u8]) -> &[u8] {
    if nal.starts_with(&[0, 0, 0, 1]) {
        &nal[4..]
    } else if nal.starts_with(&[0, 0, 1]) {
        &nal[3..]
    } else {
        nal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn mp4_recorder_writes_a_short_clip() {
        let dir = std::env::temp_dir().join("dubplanetar-mp4-smoke");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("smoke.mp4");
        let _ = std::fs::remove_file(&path);
        let mut rec = Mp4Recorder::create(&path, 64, 64).expect("encodeur");
        let mut frame = RgbaImage::from_pixel(64, 64, Rgba([20, 40, 80, 255]));
        rec.push(&frame).expect("image 1");
        frame.put_pixel(10, 10, Rgba([200, 180, 40, 255]));
        rec.push(&frame).expect("image 2");
        let n = rec.finish().expect("fermeture");
        assert_eq!(n, 2);
        let meta = std::fs::metadata(&path).expect("fichier mp4");
        assert!(meta.len() > 32, "mp4 trop petit : {}", meta.len());
        let _ = std::fs::remove_file(&path);
    }
}
