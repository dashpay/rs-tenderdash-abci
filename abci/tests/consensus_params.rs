//! Integration tests for `HashedParamsV2` canonical encoding and hashing.
//!
//! Test vector file `abci/tests/data/consensus-params-commitment-vectors.json` is
//! copied byte-identically from Tenderdash commit
//! `6b5e7cbe18994f1003479bfbb8a0e223798ac130`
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
    assert_eq!(valid.len(), 19, "expected 19 valid vectors");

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

    let expected_hex = format!(
        "0803\
         1001\
         18ffffffffffffffffff01\
         2002\
         2803\
         3a08{}3a07{}\
         4000\
         480450055806600768087009\
         7801\
         80010a8801ac02\
         980101",
        hex::encode("bls12381"),
        hex::encode("ed25519"),
    );

    let encoded = hashed_params_v2_encode(&params).unwrap();
    assert_eq!(hex::encode(&encoded), expected_hex);

    assert_eq!(HASHED_PARAMS_V2_DOMAIN, b"tenderdash/consensus-params/v2\0");
    let hash = hashed_params_v2_hash(&params).unwrap();
    assert_eq!(hash.len(), 32);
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

    for version in [-1, 0, 1, 2, 4, i32::MAX] {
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
fn hashed_params_v2_liveness_pair_defaults() {
    let hash_with_pair = |heartbeat_ns: i64, silence_ns: i64| -> [u8; 32] {
        let mut params = sample_v3_params();
        let timeout = params.timeout.as_mut().unwrap();
        timeout.proposer_heartbeat = dur_ns(heartbeat_ns);
        timeout.proposer_silence = dur_ns(silence_ns);
        hashed_params_v2_hash(&params).unwrap()
    };

    assert_eq!(
        hash_with_pair(0, 0),
        hash_with_pair(1_000_000_000, 5_000_000_000)
    );
    assert_eq!(
        hash_with_pair(10_000_000_000, 0),
        hash_with_pair(10_000_000_000, 50_000_000_000)
    );
    assert_eq!(
        hash_with_pair(0, 1_000_000_000),
        hash_with_pair(200_000_000, 1_000_000_000)
    );
    // The derived heartbeat is capped at 1s, the derived silence is at least 5s.
    assert_eq!(
        hash_with_pair(0, 10_000_000_000),
        hash_with_pair(1_000_000_000, 10_000_000_000)
    );
    assert_eq!(
        hash_with_pair(500_000_000, 0),
        hash_with_pair(500_000_000, 5_000_000_000)
    );
    // A negative heartbeat wraps in the multiplication, as Tenderdash's Go code does.
    let wrapping_hb = i64::MIN / 5 - 1;
    assert_eq!(
        hash_with_pair(wrapping_hb, 0),
        hash_with_pair(wrapping_hb, i64::MAX - 1)
    );
    // Heartbeat above i64::MAX / 5 saturates silence to i64::MAX.
    let huge_hb = i64::MAX / 5 + 1;
    assert_eq!(
        hash_with_pair(huge_hb, 0),
        hash_with_pair(huge_hb, i64::MAX)
    );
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
fn hashed_params_v2_accepts_incomplete_params_without_completeness_check() {
    let params = ConsensusParams {
        version: Some(VersionParams {
            consensus_version: 3,
        }),
        ..Default::default()
    };

    // consensus_version = 3 plus the derived default liveness pair (1s, 5s); matches Tenderdash.
    let encoded = hashed_params_v2_encode(&params).unwrap();
    assert_eq!(
        encoded,
        hex::decode("080380018094ebdc03880180e497d012").unwrap()
    );
    assert!(hashed_params_v2_hash(&params).is_ok());
}
