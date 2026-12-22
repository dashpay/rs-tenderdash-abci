use prost::Message;
use tenderdash_proto::types::{BlockParams, VersionParams, version_params::ConsensusVersion};

#[test]
fn version_params_proto_ignores_removed_app_version_field() {
    // Field 1 (removed app_version, varint = 1): tag 0x08, val 0x01
    // Field 2 (consensus_version, varint = CONSENSUS_VERSION_3 = 3): tag 0x10, val 0x03
    let wire = [0x08u8, 0x01, 0x10, 0x03];

    let decoded = VersionParams::decode(wire.as_slice()).unwrap();
    assert_eq!(decoded.consensus_version, 3);
    assert_eq!(
        decoded.consensus_version(),
        ConsensusVersion::ConsensusVersion3
    );

    // Re-encoding omits the unknown/removed field 1.
    assert_eq!(decoded.encode_to_vec(), vec![0x10, 0x03]);
}

#[test]
fn block_params_proto_witness_fields_use_tags_4_and_5() {
    // Field 1 (max_bytes = 128): tag 0x08, varint 0x80 0x01
    // Field 4 (max_witness_bytes = 1_048_576): tag 0x20, varint 0x80 0x80 0x40
    // Field 5 (witness_retention = 100): tag 0x28, varint 0x64
    // Field 3 stays reserved (upstream time_iota_ms).
    let wire = [0x08u8, 0x80, 0x01, 0x20, 0x80, 0x80, 0x40, 0x28, 0x64];

    let decoded = BlockParams::decode(wire.as_slice()).unwrap();
    assert_eq!(decoded.max_bytes, 128);
    assert_eq!(decoded.max_witness_bytes, 1_048_576);
    assert_eq!(decoded.witness_retention, 100);
    assert_eq!(decoded.encode_to_vec(), wire);
}

#[test]
fn block_params_proto_defaults_witness_fields_to_zero_when_omitted() {
    // Field 1 (max_bytes = 128): tag 0x08, varint 0x80 0x01
    // Field 2 (max_gas = 100): tag 0x10, varint 0x64
    let legacy_wire = [0x08u8, 0x80, 0x01, 0x10, 0x64];

    let decoded = BlockParams::decode(legacy_wire.as_slice()).unwrap();
    assert_eq!(decoded.max_bytes, 128);
    assert_eq!(decoded.max_gas, 100);
    assert_eq!(decoded.max_witness_bytes, 0);
    assert_eq!(decoded.witness_retention, 0);
}

#[cfg(feature = "serde")]
mod serde_tests {
    use tenderdash_proto::{
        google::protobuf::Duration,
        types::{BlockParams, ConsensusParams},
    };

    #[test]
    fn dashmate_genesis_consensus_params_deserializes() {
        let json = r#"{
            "block": {"max_bytes": "2097152", "max_gas": "57631392000", "time_iota_ms": "5000"},
            "evidence": {"max_age": "100000", "max_age_num_blocks": "100000", "max_age_duration": "172800000000000"},
            "validator": {"pub_key_types": ["bls12381"]},
            "timeout": {"propose": "50000000000", "propose_delta": "5000000000", "vote": "10000000000", "vote_delta": "1000000000"},
            "synchrony": {"message_delay": "70000000000", "precision": "1000000000"},
            "abci": {"recheck_tx": true}
        }"#;

        let params: ConsensusParams = serde_json::from_str(json).unwrap();

        let block = params.block.as_ref().expect("block present");
        assert_eq!(block.max_bytes, 2_097_152);
        assert_eq!(block.max_gas, 57_631_392_000);
        assert_eq!(block.max_witness_bytes, 0);
        assert_eq!(block.witness_retention, 0);

        let evidence = params.evidence.as_ref().expect("evidence present");
        assert_eq!(evidence.max_age_num_blocks, 100_000);
        assert_eq!(
            evidence.max_age_duration,
            Some(Duration {
                seconds: 172_800,
                nanos: 0,
            })
        );
        assert_eq!(evidence.max_bytes, 0);

        let validator = params.validator.as_ref().expect("validator present");
        assert_eq!(validator.pub_key_types, vec!["bls12381"]);
        assert_eq!(validator.voting_power_threshold, None);

        assert!(params.version.is_none());

        let synchrony = params.synchrony.as_ref().expect("synchrony present");
        assert_eq!(
            synchrony.message_delay,
            Some(Duration {
                seconds: 70,
                nanos: 0,
            })
        );
        assert_eq!(
            synchrony.precision,
            Some(Duration {
                seconds: 1,
                nanos: 0,
            })
        );

        let timeout = params.timeout.as_ref().expect("timeout present");
        assert_eq!(
            timeout.propose,
            Some(Duration {
                seconds: 50,
                nanos: 0,
            })
        );
        assert_eq!(
            timeout.propose_delta,
            Some(Duration {
                seconds: 5,
                nanos: 0,
            })
        );
        assert_eq!(
            timeout.vote,
            Some(Duration {
                seconds: 10,
                nanos: 0,
            })
        );
        assert_eq!(
            timeout.vote_delta,
            Some(Duration {
                seconds: 1,
                nanos: 0,
            })
        );
        assert_eq!(timeout.proposer_heartbeat, None);
        assert_eq!(timeout.proposer_silence, None);

        let abci = params.abci.as_ref().expect("abci present");
        assert!(abci.recheck_tx);
    }

    #[test]
    fn tenderdash_all_defaults_genesis_deserializes_with_and_without_threshold() {
        let base_json = r#"{
            "block": {
                "max_bytes": "22020096",
                "max_gas": "-1",
                "max_witness_bytes": "1048576",
                "witness_retention": "100000"
            },
            "evidence": {
                "max_age_num_blocks": "100000",
                "max_age_duration": "172800000000000",
                "max_bytes": "1048576"
            },
            "validator": {
                "pub_key_types": ["bls12381"]
            },
            "version": {
                "consensus": "3"
            },
            "synchrony": {
                "precision": "505000000",
                "message_delay": "12000000000"
            },
            "timeout": {
                "propose": "3000000000",
                "propose_delta": "500000000",
                "vote": "1000000000",
                "vote_delta": "500000000",
                "proposer_heartbeat": "1000000000",
                "proposer_silence": "5000000000"
            },
            "abci": {
                "recheck_tx": true
            }
        }"#;

        let params: ConsensusParams = serde_json::from_str(base_json).unwrap();
        let block = params.block.as_ref().unwrap();
        assert_eq!(block.max_bytes, 22_020_096);
        assert_eq!(block.max_gas, -1);
        assert_eq!(block.max_witness_bytes, 1_048_576);
        assert_eq!(block.witness_retention, 100_000);
        assert_eq!(params.version.as_ref().unwrap().consensus_version, 3);
        assert_eq!(
            params.validator.as_ref().unwrap().voting_power_threshold,
            None
        );
        assert_eq!(
            params.synchrony.as_ref().unwrap().precision,
            Some(Duration {
                seconds: 0,
                nanos: 505_000_000,
            })
        );
        assert_eq!(
            params.timeout.as_ref().unwrap().proposer_heartbeat,
            Some(Duration {
                seconds: 1,
                nanos: 0,
            })
        );
        assert_eq!(
            params.timeout.as_ref().unwrap().proposer_silence,
            Some(Duration {
                seconds: 5,
                nanos: 0,
            })
        );

        let with_zero_threshold = base_json.replace(
            r#""pub_key_types": ["bls12381"]"#,
            r#""pub_key_types": ["bls12381"], "threshold": 0"#,
        );
        let params: ConsensusParams = serde_json::from_str(&with_zero_threshold).unwrap();
        assert_eq!(
            params.validator.as_ref().unwrap().voting_power_threshold,
            Some(0)
        );

        let with_pos_threshold = base_json.replace(
            r#""pub_key_types": ["bls12381"]"#,
            r#""pub_key_types": ["bls12381"], "threshold": 12345678901"#,
        );
        let params: ConsensusParams = serde_json::from_str(&with_pos_threshold).unwrap();
        assert_eq!(
            params.validator.as_ref().unwrap().voting_power_threshold,
            Some(12_345_678_901)
        );
    }

    #[test]
    fn block_params_witness_fields_round_trip_as_quoted_strings() {
        let json = r#"{"max_bytes":"2097152","max_gas":"-1","max_witness_bytes":"1048576","witness_retention":"100000"}"#;
        let parsed: BlockParams = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.max_bytes, 2_097_152);
        assert_eq!(parsed.max_gas, -1);
        assert_eq!(parsed.max_witness_bytes, 1_048_576);
        assert_eq!(parsed.witness_retention, 100_000);

        let value = serde_json::to_value(parsed).unwrap();
        assert_eq!(value["max_witness_bytes"], serde_json::json!("1048576"));
        assert_eq!(value["witness_retention"], serde_json::json!("100000"));

        // Absent witness fields still default to zero for legacy JSON.
        let legacy: BlockParams =
            serde_json::from_str(r#"{"max_bytes":"2097152","max_gas":"500000000"}"#).unwrap();
        assert_eq!(legacy.max_witness_bytes, 0);
        assert_eq!(legacy.witness_retention, 0);
    }

    #[test]
    fn duration_serde_round_trips_and_rejects_invalid_and_out_of_range() {
        for (raw, expected) in [
            (
                "0",
                Duration {
                    seconds: 0,
                    nanos: 0,
                },
            ),
            (
                "505000000",
                Duration {
                    seconds: 0,
                    nanos: 505_000_000,
                },
            ),
            (
                "-505000000",
                Duration {
                    seconds: 0,
                    nanos: -505_000_000,
                },
            ),
            (
                "9223372036854775807",
                Duration {
                    seconds: 9_223_372_036,
                    nanos: 854_775_807,
                },
            ),
            (
                "315576000000999999999",
                Duration {
                    seconds: 315_576_000_000,
                    nanos: 999_999_999,
                },
            ),
            (
                "-315576000000999999999",
                Duration {
                    seconds: -315_576_000_000,
                    nanos: -999_999_999,
                },
            ),
        ] {
            let quoted = format!("\"{raw}\"");
            let decoded: Duration = serde_json::from_str(&quoted).unwrap();
            assert_eq!(decoded, expected, "raw={raw}");
            let encoded = serde_json::to_string(&decoded).unwrap();
            assert_eq!(encoded, quoted, "round-trip raw={raw}");
        }

        // Unparsable or out-of-range durations must fail, never default.
        for bad in [
            r#""""#,
            r#""not-a-number""#,
            r#""12.34""#,
            r#""10s""#,
            r#""315576000001000000000""#,
            r#""-315576000001000000000""#,
            r#""9999999999999999999999999999999999999999""#,
        ] {
            assert!(
                serde_json::from_str::<Duration>(bad).is_err(),
                "expected error for {bad}"
            );
        }

        // Out-of-range or sign-mismatched Duration values must fail to serialize.
        for bad_dur in [
            Duration {
                seconds: 315_576_000_001,
                nanos: 0,
            },
            Duration {
                seconds: -315_576_000_001,
                nanos: 0,
            },
            Duration {
                seconds: 0,
                nanos: 1_000_000_000,
            },
            Duration {
                seconds: 1,
                nanos: -1,
            },
        ] {
            assert!(
                serde_json::to_string(&bad_dur).is_err(),
                "expected serialize error for {bad_dur:?}"
            );
        }
    }

    #[test]
    fn consensus_params_rejects_non_numeric_strings() {
        for bad_json in [
            r#"{"block":{"max_bytes":"abc"}}"#,
            r#"{"block":{"max_witness_bytes":"abc"}}"#,
            r#"{"block":{"witness_retention":"1.5"}}"#,
            r#"{"version":{"consensus":"three"}}"#,
            r#"{"timeout":{"propose":"3s"}}"#,
            r#"{"evidence":{"max_age_duration":"nope"}}"#,
            r#"{"validator":{"pub_key_types":["bls12381"],"threshold":"100"}}"#,
        ] {
            assert!(
                serde_json::from_str::<ConsensusParams>(bad_json).is_err(),
                "expected error for {bad_json}"
            );
        }
    }

    #[test]
    fn validator_and_abci_fields_default_when_omitted_in_json() {
        let json = r#"{"validator": {"threshold": 0}, "abci": {}}"#;
        let params: ConsensusParams = serde_json::from_str(json).unwrap();

        let validator = params.validator.as_ref().expect("validator present");
        assert!(validator.pub_key_types.is_empty());
        assert_eq!(validator.voting_power_threshold, Some(0));

        let abci = params.abci.as_ref().expect("abci present");
        assert!(!abci.recheck_tx);
    }

    #[test]
    fn stated_groups_zero_omitted_non_duration_fields_and_preserve_explicit_zero_durations() {
        // Stated block/evidence/version/abci groups zero omitted members (e.g.
        // block.max_gas is 0, not Tenderdash's -1 default; abci.recheck_tx is
        // false, not true).
        let partial: ConsensusParams = serde_json::from_str(
            r#"{
                "block": {"max_bytes": "22020096"},
                "evidence": {"max_age_num_blocks": "100"},
                "version": {},
                "abci": {"recheck_tx": false}
            }"#,
        )
        .unwrap();

        let block = partial.block.as_ref().expect("block present");
        assert_eq!(block.max_bytes, 22_020_096);
        assert_eq!(block.max_gas, 0);
        assert_eq!(block.max_witness_bytes, 0);
        assert_eq!(block.witness_retention, 0);

        let evidence = partial.evidence.as_ref().expect("evidence present");
        assert_eq!(evidence.max_age_num_blocks, 100);
        assert_eq!(evidence.max_age_duration, None);
        assert_eq!(evidence.max_bytes, 0);

        assert_eq!(partial.version.as_ref().unwrap().consensus_version, 0);
        assert!(!partial.abci.as_ref().unwrap().recheck_tx);

        // An empty stated block zeroes all fields.
        let empty_block: ConsensusParams = serde_json::from_str(r#"{"block": {}}"#).unwrap();
        let block = empty_block.block.as_ref().expect("block present");
        assert_eq!(block.max_bytes, 0);
        assert_eq!(block.max_gas, 0);
        assert_eq!(block.max_witness_bytes, 0);
        assert_eq!(block.witness_retention, 0);

        // Explicit "0" durations stay Some(0) distinct from omitted None.
        let zero_durs: ConsensusParams = serde_json::from_str(
            r#"{
                "synchrony": {"precision": "0"},
                "timeout": {"propose": "0"}
            }"#,
        )
        .unwrap();
        let synchrony = zero_durs.synchrony.as_ref().expect("synchrony present");
        assert_eq!(
            synchrony.precision,
            Some(Duration {
                seconds: 0,
                nanos: 0,
            })
        );
        assert_eq!(synchrony.message_delay, None);

        let timeout = zero_durs.timeout.as_ref().expect("timeout present");
        assert_eq!(
            timeout.propose,
            Some(Duration {
                seconds: 0,
                nanos: 0,
            })
        );
        assert_eq!(timeout.propose_delta, None);

        // Wrong type for validator.pub_key_types is rejected.
        assert!(
            serde_json::from_str::<ConsensusParams>(
                r#"{"validator": {"pub_key_types": "bls12381"}}"#
            )
            .is_err()
        );
    }
}
