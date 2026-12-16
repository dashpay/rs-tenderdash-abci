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
    use tenderdash_proto::types::BlockParams;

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
}
