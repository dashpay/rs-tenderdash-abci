//! Integration tests for `HashedParamsV2` canonical encoding and hashing.
//!
//! Test vector file `abci/tests/data/consensus-params-commitment-vectors.json` is
//! copied byte-identically from Tenderdash commit
//! `a5dd525af370f46876e77257ae297a78b532fe55`
//! (`spec/consensus/consensus-params-commitment-vectors.json`).

#![cfg(feature = "crypto")]

use tenderdash_abci::{
    consensus_params::{
        HASHED_PARAMS_V2_DOMAIN, HashedParamsError, hashed_params_v2_encode, hashed_params_v2_hash,
    },
    proto::{
        google::protobuf::Duration,
        types::{
            AbciParams, BlockParams, ConsensusParams, EvidenceParams, SynchronyParams,
            TimeoutParams, ValidatorParams, VersionParams,
        },
    },
};

fn dur_ns(ns: i64) -> Option<Duration> {
    Some(Duration {
        seconds: ns / 1_000_000_000,
        nanos: (ns % 1_000_000_000) as i32,
    })
}

fn sample_v3_params() -> ConsensusParams {
    ConsensusParams {
        block: Some(BlockParams {
            max_bytes: 2_000_000,
            max_gas: 30,
            max_witness_bytes: 500_000,
            witness_retention: 1000,
        }),
        evidence: Some(EvidenceParams {
            max_age_num_blocks: 100,
            max_age_duration: dur_ns(3_600_000_000_000),
            max_bytes: 1000,
        }),
        validator: Some(ValidatorParams {
            pub_key_types: vec!["bls12381".to_string(), "ed25519".to_string()],
            voting_power_threshold: Some(150),
        }),
        version: Some(VersionParams {
            consensus_version: 3,
        }),
        synchrony: Some(SynchronyParams {
            message_delay: dur_ns(2_000_000_000),
            precision: dur_ns(1_000_000_000),
        }),
        timeout: Some(TimeoutParams {
            propose: dur_ns(3_000_000_000),
            propose_delta: dur_ns(4_000_000_000),
            vote: dur_ns(5_000_000_000),
            vote_delta: dur_ns(6_000_000_000),
            proposer_heartbeat: dur_ns(7_000_000_000),
            proposer_silence: dur_ns(40_000_000_000),
        }),
        abci: Some(AbciParams { recheck_tx: true }),
    }
}

#[cfg(feature = "serde")]
#[test]
fn hashed_params_v2_matches_all_valid_vectors() {
    let raw = include_str!("data/consensus-params-commitment-vectors.json");
    let root: serde_json::Value = serde_json::from_str(raw).expect("parse vectors JSON");
    let valid = root["valid"]
        .as_array()
        .expect("vectors JSON has `valid` array");
    assert_eq!(valid.len(), 17, "expected 17 valid vectors");

    for entry in valid {
        let name = entry["name"].as_str().expect("vector name");
        let expected_encoding = entry["encoding"].as_str().expect("vector encoding");
        let expected_hash = entry["hash"].as_str().expect("vector hash");
        let params: ConsensusParams = serde_json::from_value(entry["params"].clone())
            .unwrap_or_else(|e| panic!("deserialize params failed for {name:?}: {e}"));

        let encoding = hashed_params_v2_encode(&params)
            .unwrap_or_else(|e| panic!("encode failed for {name:?}: {e}"));
        assert_eq!(
            hex::encode(&encoding),
            expected_encoding,
            "encoding mismatch for {name:?}"
        );

        let hash = hashed_params_v2_hash(&params)
            .unwrap_or_else(|e| panic!("hash failed for {name:?}: {e}"));
        assert_eq!(
            hex::encode(hash),
            expected_hash,
            "hash mismatch for {name:?}"
        );
    }
}

/// Consensus version 4 keeps the rule of version 3: only the version itself, the first field,
/// differs in the encoding.
#[cfg(feature = "serde")]
#[test]
fn hashed_params_v2_encodes_version_4_like_version_3() {
    let raw = include_str!("data/consensus-params-commitment-vectors.json");
    let root: serde_json::Value = serde_json::from_str(raw).expect("parse vectors JSON");
    for entry in root["valid"].as_array().expect("the `valid` array") {
        let version_3 = entry["encoding"].as_str().expect("vector encoding");
        let expected = format!("0804{}", version_3.strip_prefix("0803").expect("version 3"));
        let mut params: ConsensusParams =
            serde_json::from_value(entry["params"].clone()).expect("deserialize params");
        params.version = Some(VersionParams {
            consensus_version: 4,
        });

        let encoding = hashed_params_v2_encode(&params).expect("encode");
        assert_eq!(hex::encode(&encoding), expected, "{}", entry["name"]);
        let hash = lhash::sha256(&[HASHED_PARAMS_V2_DOMAIN, &encoding].concat());
        assert_eq!(hashed_params_v2_hash(&params), Ok(hash));
    }
}

#[cfg(feature = "serde")]
#[test]
fn hashed_params_v2_rejects_all_invalid_params_vectors() {
    let raw = include_str!("data/consensus-params-commitment-vectors.json");
    let root: serde_json::Value = serde_json::from_str(raw).expect("parse vectors JSON");
    let invalid_params = root["invalid_params"]
        .as_array()
        .expect("vectors JSON has `invalid_params` array");
    assert_eq!(invalid_params.len(), 6, "expected 6 invalid_params vectors");

    for entry in invalid_params {
        let name = entry["name"].as_str().expect("vector name");
        let params: ConsensusParams = serde_json::from_value(entry["params"].clone())
            .unwrap_or_else(|e| panic!("deserialize params failed for {name:?}: {e}"));

        assert!(
            matches!(
                hashed_params_v2_encode(&params),
                Err(HashedParamsError::NonPositiveProposerLiveness { .. })
            ),
            "expected NonPositiveProposerLiveness on encode for {name:?}"
        );
        assert!(
            matches!(
                hashed_params_v2_hash(&params),
                Err(HashedParamsError::NonPositiveProposerLiveness { .. })
            ),
            "expected NonPositiveProposerLiveness on hash for {name:?}"
        );
    }
}

#[test]
fn hashed_params_v2_matches_hand_encoded_canonical_bytes() {
    let params = ConsensusParams {
        block: Some(BlockParams {
            max_bytes: 1,
            max_gas: -1,
            max_witness_bytes: 0,
            witness_retention: 1,
        }),
        evidence: Some(EvidenceParams {
            max_age_num_blocks: 2,
            max_age_duration: dur_ns(3),
            max_bytes: 0,
        }),
        validator: Some(ValidatorParams {
            pub_key_types: vec!["bls12381".to_string(), "ed25519".to_string()],
            voting_power_threshold: Some(0),
        }),
        version: Some(VersionParams {
            consensus_version: 3,
        }),
        synchrony: Some(SynchronyParams {
            message_delay: dur_ns(4),
            precision: dur_ns(5),
        }),
        timeout: Some(TimeoutParams {
            propose: dur_ns(6),
            propose_delta: dur_ns(7),
            vote: dur_ns(8),
            vote_delta: dur_ns(9),
            proposer_heartbeat: dur_ns(10),
            proposer_silence: dur_ns(300),
        }),
        abci: Some(AbciParams { recheck_tx: true }),
    };

    // Tag 8 (validator_voting_power_threshold) is plain uint64, so 0 is omitted.
    let expected_hex = format!(
        "0803\
         1001\
         18ffffffffffffffffff01\
         2002\
         2803\
         3a08{}3a07{}\
         480450055806600768087009\
         7801\
         80010a8801ac02\
         980101",
        hex::encode("bls12381"),
        hex::encode("ed25519"),
    );

    let encoded = hashed_params_v2_encode(&params).unwrap();
    assert_eq!(hex::encode(&encoded), expected_hex);

    // Omitted threshold (None) also maps to 0 and produces identical bytes.
    let mut none_threshold = params.clone();
    none_threshold
        .validator
        .as_mut()
        .unwrap()
        .voting_power_threshold = None;
    assert_eq!(hashed_params_v2_encode(&none_threshold).unwrap(), encoded);

    // Positive threshold is encoded at tag 8 (0x40).
    let mut pos_threshold = params.clone();
    pos_threshold
        .validator
        .as_mut()
        .unwrap()
        .voting_power_threshold = Some(1);
    let expected_pos_hex = format!(
        "0803\
         1001\
         18ffffffffffffffffff01\
         2002\
         2803\
         3a08{}3a07{}\
         4001\
         480450055806600768087009\
         7801\
         80010a8801ac02\
         980101",
        hex::encode("bls12381"),
        hex::encode("ed25519"),
    );
    assert_eq!(
        hex::encode(hashed_params_v2_encode(&pos_threshold).unwrap()),
        expected_pos_hex
    );

    assert_eq!(HASHED_PARAMS_V2_DOMAIN, b"tenderdash/consensus-params/v2\0");
    let hash = hashed_params_v2_hash(&params).unwrap();
    assert_eq!(
        hex::encode(hash),
        "80148e11b06ef30f8a2a8d09a29f97b5986c70180cd55889e77d227bf2d38f37"
    );
}

#[test]
fn hashed_params_v2_rejects_unsupported_consensus_versions() {
    let mut params = sample_v3_params();

    params.version = None;
    assert_eq!(
        hashed_params_v2_encode(&params),
        Err(HashedParamsError::UnsupportedConsensusVersion(0))
    );
    assert_eq!(
        hashed_params_v2_hash(&params),
        Err(HashedParamsError::UnsupportedConsensusVersion(0))
    );

    for version in [-1, 0, 1, 2, 5, i32::MAX] {
        params.version = Some(VersionParams {
            consensus_version: version,
        });
        assert_eq!(
            hashed_params_v2_encode(&params),
            Err(HashedParamsError::UnsupportedConsensusVersion(version)),
            "version={version}"
        );
        assert_eq!(
            hashed_params_v2_hash(&params),
            Err(HashedParamsError::UnsupportedConsensusVersion(version)),
            "version={version}"
        );
    }
}

#[test]
fn hashed_params_v2_rejects_non_positive_proposer_liveness() {
    let cases: &[(Option<i64>, Option<i64>, i64, i64)] = &[
        (None, None, 0, 0),
        (Some(0), Some(0), 0, 0),
        (Some(10_000_000_000), Some(0), 10_000_000_000, 0),
        (Some(0), Some(1_000_000_000), 0, 1_000_000_000),
        (Some(10_000_000_000), None, 10_000_000_000, 0),
        (None, Some(1_000_000_000), 0, 1_000_000_000),
        (Some(-1), Some(5_000_000_000), -1, 5_000_000_000),
        (Some(1_000_000_000), Some(-1), 1_000_000_000, -1),
    ];

    for &(hb, sil, expected_hb, expected_sil) in cases {
        let mut params = sample_v3_params();
        let timeout = params.timeout.as_mut().unwrap();
        timeout.proposer_heartbeat = hb.and_then(dur_ns);
        timeout.proposer_silence = sil.and_then(dur_ns);

        let expected_err = HashedParamsError::NonPositiveProposerLiveness {
            heartbeat_ns: expected_hb,
            silence_ns: expected_sil,
        };
        assert_eq!(
            hashed_params_v2_encode(&params),
            Err(expected_err.clone()),
            "encode hb={hb:?} sil={sil:?}"
        );
        assert_eq!(
            hashed_params_v2_hash(&params),
            Err(expected_err),
            "hash hb={hb:?} sil={sil:?}"
        );
    }

    let mut no_timeout = sample_v3_params();
    no_timeout.timeout = None;
    let expected_zero = HashedParamsError::NonPositiveProposerLiveness {
        heartbeat_ns: 0,
        silence_ns: 0,
    };
    assert_eq!(
        hashed_params_v2_encode(&no_timeout),
        Err(expected_zero.clone())
    );
    assert_eq!(hashed_params_v2_hash(&no_timeout), Err(expected_zero));

    let hash_with_pair = |heartbeat_ns: i64, silence_ns: i64| -> [u8; 32] {
        let mut params = sample_v3_params();
        let timeout = params.timeout.as_mut().unwrap();
        timeout.proposer_heartbeat = dur_ns(heartbeat_ns);
        timeout.proposer_silence = dur_ns(silence_ns);
        hashed_params_v2_hash(&params).unwrap()
    };
    assert_ne!(
        hash_with_pair(2_000_000_000, 9_000_000_000),
        hash_with_pair(2_000_000_000, 10_000_000_000)
    );
}

#[test]
fn hashed_params_v2_rejects_invalid_and_overflowing_durations() {
    let mut params = sample_v3_params();
    params.evidence.as_mut().unwrap().max_age_duration = Some(Duration {
        seconds: 1,
        nanos: -1,
    });
    assert!(matches!(
        hashed_params_v2_encode(&params),
        Err(HashedParamsError::InvalidDuration {
            field: "evidence.max_age_duration",
            ..
        })
    ));

    let mut params = sample_v3_params();
    params.timeout.as_mut().unwrap().propose = Some(Duration {
        seconds: 0,
        nanos: 1_000_000_000,
    });
    assert!(matches!(
        hashed_params_v2_encode(&params),
        Err(HashedParamsError::InvalidDuration {
            field: "timeout.propose",
            ..
        })
    ));

    let mut params = sample_v3_params();
    params.synchrony.as_mut().unwrap().message_delay = Some(Duration {
        seconds: 10_000_000_000,
        nanos: 0,
    });
    assert!(matches!(
        hashed_params_v2_encode(&params),
        Err(HashedParamsError::DurationOutOfRange {
            field: "synchrony.message_delay",
            ..
        })
    ));
}

#[test]
fn hashed_params_v2_accepts_incomplete_params_with_positive_liveness() {
    let params = ConsensusParams {
        version: Some(VersionParams {
            consensus_version: 3,
        }),
        timeout: Some(TimeoutParams {
            proposer_heartbeat: dur_ns(1_000_000_000),
            proposer_silence: dur_ns(5_000_000_000),
            ..Default::default()
        }),
        ..Default::default()
    };

    // consensus_version = 3 plus explicit positive liveness pair (1s, 5s); all other fields omitted.
    let encoded = hashed_params_v2_encode(&params).unwrap();
    assert_eq!(
        encoded,
        hex::decode("080380018094ebdc03880180e497d012").unwrap()
    );
    assert_eq!(
        hex::encode(hashed_params_v2_hash(&params).unwrap()),
        "d724494a8c9dafb98a4bb8d95489ec580ce434c4f8ef7328929e435541bae01d"
    );
}
