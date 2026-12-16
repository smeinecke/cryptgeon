use bs62;
use ring::rand::SecureRandom;
use serde::{Deserialize, Serialize};

use crate::config;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct NoteMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub views: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expiration: Option<u32>,
    #[serde(default, with = "serde_bytes")]
    pub extra: Vec<u8>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CreateRequest {
    pub meta: NoteMeta,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
pub struct CreateResponse {
    pub id: String,
}

#[derive(Serialize, Deserialize)]
pub struct MetaResponse {
    pub meta: NoteMeta,
}

#[derive(Serialize, Deserialize)]
pub struct NoteResponse {
    pub meta: NoteMeta,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
}

pub fn generate_id() -> String {
    let mut result = "".to_owned();
    let mut id: [u8; 1] = [0; 1];
    let sr = ring::rand::SystemRandom::new();

    for _ in 0..*config::ID_LENGTH {
        sr.fill(&mut id).expect("system RNG failed");
        result.push_str(&bs62::encode_data(&id));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ids_match_valid_id_shape() {
        for _ in 0..64 {
            let id = generate_id();
            assert!(id.len() >= *config::ID_LENGTH as usize);
            assert!(id.len() <= (*config::ID_LENGTH as usize) * 2);
            assert!(id.bytes().all(|b| b.is_ascii_alphanumeric()));
        }
    }

    #[test]
    fn generated_ids_do_not_collide() {
        let ids: std::collections::HashSet<String> = (0..256).map(|_| generate_id()).collect();
        assert_eq!(ids.len(), 256);
    }

    #[test]
    fn note_meta_msgpack_roundtrip() {
        let meta = NoteMeta {
            views: Some(3),
            expiration: Some(60),
            extra: vec![1, 2, 3],
        };
        let bytes = rmp_serde::to_vec_named(&meta).unwrap();
        let back: NoteMeta = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(back.views, Some(3));
        assert_eq!(back.expiration, Some(60));
        assert_eq!(back.extra, vec![1, 2, 3]);
    }

    #[test]
    fn note_response_serializes_data_as_msgpack_bin() {
        // Regression: without serde_bytes, Vec<u8> was serialized as a msgpack
        // array of integers - up to 2x wire inflation for random ciphertext and
        // heavy decode amplification in clients. bin16 marker is 0xc5.
        let res = NoteResponse {
            meta: NoteMeta {
                views: Some(1),
                expiration: None,
                extra: vec![],
            },
            data: vec![1u8, 2, 3, 4],
        };
        let bytes = rmp_serde::to_vec_named(&res).unwrap();
        // 0xc4 is bin8: the 4-byte payload must use it, not the array marker 0x94.
        let bin8 = bytes.iter().position(|b| *b == 0xc4);
        assert!(bin8.is_some(), "data must serialize as msgpack bin");
        assert!(!bytes.contains(&0x94), "data must not serialize as array");
    }

    #[test]
    fn create_request_accepts_both_bin_and_array_data() {
        // Clients before the bin-format fix (and any non-standard client) may
        // still send data as a msgpack array of ints; both forms must parse.
        #[derive(serde::Serialize)]
        struct CreateBin {
            meta: NoteMeta,
            #[serde(with = "serde_bytes")]
            data: Vec<u8>,
        }
        #[derive(serde::Serialize)]
        struct CreateArray {
            meta: NoteMeta,
            data: Vec<u8>,
        }
        let meta = NoteMeta {
            views: Some(1),
            expiration: None,
            extra: vec![],
        };
        let bin_body = rmp_serde::to_vec_named(&CreateBin {
            meta: meta.clone(),
            data: vec![9u8; 3],
        })
        .unwrap();
        let array_body = rmp_serde::to_vec_named(&CreateArray {
            meta,
            data: vec![9u8; 3],
        })
        .unwrap();
        for body in [bin_body, array_body] {
            let parsed: CreateRequest = rmp_serde::from_slice(&body).unwrap();
            assert_eq!(parsed.data, vec![9u8; 3]);
        }
    }

    #[test]
    fn note_meta_missing_extra_defaults_empty() {
        let bytes = rmp_serde::to_vec_named(&serde_json::json!({ "views": 1 })).unwrap();
        let meta: NoteMeta = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(meta.views, Some(1));
        assert!(meta.extra.is_empty());
    }
}
