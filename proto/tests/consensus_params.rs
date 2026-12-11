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
fn block_params_proto_round_trip_with_witness_fields() {
    let params = BlockParams {
        max_bytes: 2_097_152,
        max_gas: 500_000_000,
        max_witness_bytes: 1_048_576,
        witness_retention: 100,
    };

    let encoded = params.encode_to_vec();
    let decoded = BlockParams::decode(encoded.as_slice()).unwrap();

    assert_eq!(decoded, params);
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

#[test]
#[cfg(feature = "serde")]
fn consensus_params_genesis_json_without_witness_fields_defaults_to_zero() {
    use tenderdash_proto::types::ConsensusParams;

    let json = r#"
    {
        "block": {
            "max_bytes": "2097152",
            "max_gas": "500000000"
        },
        "evidence": {
            "max_age_num_blocks": "10000",
            "max_age_duration": "172800000000000",
            "max_bytes": "0"
        },
        "validator": {
            "pub_key_types": ["bls12381"]
        },
        "version": {
            "consensus_version": "1"
        },
        "synchrony": {
            "precision": "500000000",
            "message_delay": "60000000000"
        },
        "timeout": {
            "propose": "40000000000",
            "propose_delta": "5000000000",
            "vote": "40000000000",
            "vote_delta": "5000000000",
            "bypass_commit_timeout": true
        },
        "abci": {
            "recheck_tx": true
        }
    }
    "#;

    let params: ConsensusParams = serde_json::from_str(json).unwrap();
    let block = params.block.expect("block params present");
    assert_eq!(block.max_bytes, 2_097_152);
    assert_eq!(block.max_gas, 500_000_000);
    assert_eq!(block.max_witness_bytes, 0);
    assert_eq!(block.witness_retention, 0);
}
