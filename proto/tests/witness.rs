use prost::Message;
use tenderdash_proto::{
    abci::{
        CheckTxType, RequestCheckTx, RequestFinalizeBlock, RequestPrepareProposal,
        RequestProcessProposal, ResponsePrepareProposal, TxRecord, tx_record::TxAction,
    },
    types::{
        Block, CanonicalPartSetHeader, CanonicalProposal, PartSetHeader, Proposal, WitnessData,
    },
};

#[test]
fn check_tx_witness_round_trip() {
    let with_witness = RequestCheckTx {
        tx: b"envelope-tx".to_vec(),
        r#type: CheckTxType::New.into(),
        witness: b"witness-bytes".to_vec(),
    };
    let wire = with_witness.encode_to_vec();
    let decoded = RequestCheckTx::decode(wire.as_slice()).unwrap();
    assert_eq!(decoded, with_witness);

    let without_witness = RequestCheckTx {
        tx: b"plain-tx".to_vec(),
        r#type: CheckTxType::Recheck.into(),
        witness: Vec::new(),
    };
    let decoded = RequestCheckTx::decode(without_witness.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, without_witness);
    assert!(decoded.witness.is_empty());
}

#[test]
fn prepare_proposal_witness_round_trip() {
    let with_witnesses = RequestPrepareProposal {
        max_tx_bytes: 2_097_152,
        txs: vec![b"tx0".to_vec(), b"tx1".to_vec(), b"tx2".to_vec()],
        height: 42,
        witnesses: vec![b"w0".to_vec(), Vec::new(), b"w2".to_vec()],
        max_witness_bytes: 1_048_576,
        ..Default::default()
    };
    let decoded =
        RequestPrepareProposal::decode(with_witnesses.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, with_witnesses);
    assert_eq!(decoded.witnesses.len(), 3);
    assert!(decoded.witnesses[1].is_empty());

    let empty_witnesses = RequestPrepareProposal {
        max_tx_bytes: 2_097_152,
        txs: vec![b"tx0".to_vec()],
        height: 43,
        witnesses: Vec::new(),
        max_witness_bytes: 0,
        ..Default::default()
    };
    let decoded =
        RequestPrepareProposal::decode(empty_witnesses.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, empty_witnesses);
    assert!(decoded.witnesses.is_empty());
    assert_eq!(decoded.max_witness_bytes, 0);
}

#[test]
fn process_proposal_witness_round_trip() {
    let part_set_header = PartSetHeader {
        total: 2,
        hash: vec![0x11; 32],
    };

    let with_witnesses = RequestProcessProposal {
        txs: vec![b"tx0".to_vec(), b"tx1".to_vec()],
        height: 10,
        witnesses: vec![b"w0".to_vec(), Vec::new()],
        witnesses_omitted: false,
        witness_part_set_header: Some(part_set_header.clone()),
        ..Default::default()
    };
    let decoded =
        RequestProcessProposal::decode(with_witnesses.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, with_witnesses);
    assert!(decoded.witnesses[1].is_empty());

    let empty_witnesses = RequestProcessProposal {
        txs: vec![b"tx0".to_vec()],
        height: 11,
        witnesses: Vec::new(),
        witnesses_omitted: false,
        witness_part_set_header: None,
        ..Default::default()
    };
    let decoded =
        RequestProcessProposal::decode(empty_witnesses.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, empty_witnesses);
    assert!(decoded.witnesses.is_empty());
    assert!(!decoded.witnesses_omitted);
    assert!(decoded.witness_part_set_header.is_none());

    let omitted_with_header = RequestProcessProposal {
        txs: vec![b"tx0".to_vec()],
        height: 12,
        witnesses: Vec::new(),
        witnesses_omitted: true,
        witness_part_set_header: Some(part_set_header),
        ..Default::default()
    };
    let decoded =
        RequestProcessProposal::decode(omitted_with_header.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, omitted_with_header);

    // Omitted witnesses without a part-set header must still round-trip faithfully.
    let omitted_without_header = RequestProcessProposal {
        txs: vec![b"tx0".to_vec()],
        height: 13,
        witnesses: Vec::new(),
        witnesses_omitted: true,
        witness_part_set_header: None,
        ..Default::default()
    };
    let decoded =
        RequestProcessProposal::decode(omitted_without_header.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, omitted_without_header);
    assert!(decoded.witnesses.is_empty());
    assert!(decoded.witnesses_omitted);
    assert!(decoded.witness_part_set_header.is_none());
}

#[test]
fn tx_record_witness_round_trip() {
    let response = ResponsePrepareProposal {
        tx_records: vec![
            TxRecord {
                action: TxAction::Unmodified.into(),
                tx: b"tx0".to_vec(),
                witness: b"w0".to_vec(),
            },
            TxRecord {
                action: TxAction::Added.into(),
                tx: b"tx1".to_vec(),
                witness: Vec::new(),
            },
            TxRecord {
                action: TxAction::Removed.into(),
                tx: b"tx2".to_vec(),
                witness: b"ignored-on-removed".to_vec(),
            },
        ],
        ..Default::default()
    };

    let decoded = ResponsePrepareProposal::decode(response.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, response);
    assert_eq!(decoded.tx_records[0].witness, b"w0");
    assert!(decoded.tx_records[1].witness.is_empty());
}

#[test]
fn block_and_finalize_block_witness_part_set_header_round_trip() {
    let with_header = RequestFinalizeBlock {
        block: Some(Block {
            witness_part_set_header: Some(PartSetHeader {
                total: 3,
                hash: vec![0x22; 32],
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    let decoded = RequestFinalizeBlock::decode(with_header.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, with_header);

    let without_header = Block {
        witness_part_set_header: None,
        ..Default::default()
    };
    let decoded = Block::decode(without_header.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, without_header);
    assert!(decoded.witness_part_set_header.is_none());
}

#[test]
fn witness_data_round_trip() {
    let populated = WitnessData {
        witnesses: vec![b"w0".to_vec(), Vec::new(), b"w2".to_vec()],
    };
    let decoded = WitnessData::decode(populated.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, populated);
    assert!(decoded.witnesses[1].is_empty());

    let empty = WitnessData {
        witnesses: Vec::new(),
    };
    let wire = empty.encode_to_vec();
    assert!(wire.is_empty());
    let decoded = WitnessData::decode(wire.as_slice()).unwrap();
    assert_eq!(decoded, empty);
}

#[test]
fn proposal_and_canonical_proposal_witness_part_set_header_round_trip() {
    let proposal = Proposal {
        height: 7,
        witness_part_set_header: Some(PartSetHeader {
            total: 4,
            hash: vec![0x33; 32],
        }),
        ..Default::default()
    };
    let decoded = Proposal::decode(proposal.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, proposal);

    let canonical_with = CanonicalProposal {
        height: 7,
        chain_id: "dash".to_string(),
        witness_part_set_header: Some(CanonicalPartSetHeader {
            total: 4,
            hash: vec![0x33; 32],
        }),
        ..Default::default()
    };
    let decoded = CanonicalProposal::decode(canonical_with.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, canonical_with);

    let canonical_without = CanonicalProposal {
        height: 7,
        chain_id: "dash".to_string(),
        witness_part_set_header: None,
        ..Default::default()
    };
    let decoded = CanonicalProposal::decode(canonical_without.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, canonical_without);
    assert!(decoded.witness_part_set_header.is_none());
}

#[test]
fn legacy_wire_messages_without_witness_fields_decode_to_defaults() {
    // RequestCheckTx: field 1 (tx = b"ab") = 0x0a 0x02 'a' 'b', field 2 (type = Recheck = 1) = 0x10 0x01
    let check_tx_wire = [0x0au8, 0x02, b'a', b'b', 0x10, 0x01];
    let check_tx = RequestCheckTx::decode(check_tx_wire.as_slice()).unwrap();
    assert_eq!(check_tx.tx, b"ab");
    assert_eq!(check_tx.r#type, i32::from(CheckTxType::Recheck));
    assert!(check_tx.witness.is_empty());
    assert_eq!(check_tx.encode_to_vec(), check_tx_wire);

    // RequestPrepareProposal: field 1 (max_tx_bytes = 128) = 0x08 0x80 0x01,
    // field 2 (txs[0] = b"tx") = 0x12 0x02 't' 'x', field 5 (height = 9) = 0x28 0x09
    let prepare_wire = [0x08u8, 0x80, 0x01, 0x12, 0x02, b't', b'x', 0x28, 0x09];
    let prepare = RequestPrepareProposal::decode(prepare_wire.as_slice()).unwrap();
    assert_eq!(prepare.max_tx_bytes, 128);
    assert_eq!(prepare.txs, vec![b"tx".to_vec()]);
    assert_eq!(prepare.height, 9);
    assert!(prepare.witnesses.is_empty());
    assert_eq!(prepare.max_witness_bytes, 0);
    assert_eq!(prepare.encode_to_vec(), prepare_wire);

    // RequestProcessProposal: field 1 (txs[0] = b"tx") = 0x0a 0x02 't' 'x',
    // field 5 (height = 9) = 0x28 0x09
    let process_wire = [0x0au8, 0x02, b't', b'x', 0x28, 0x09];
    let process = RequestProcessProposal::decode(process_wire.as_slice()).unwrap();
    assert_eq!(process.txs, vec![b"tx".to_vec()]);
    assert_eq!(process.height, 9);
    assert!(process.witnesses.is_empty());
    assert!(!process.witnesses_omitted);
    assert!(process.witness_part_set_header.is_none());
    assert_eq!(process.encode_to_vec(), process_wire);

    // TxRecord: field 1 (action = Unmodified = 1) = 0x08 0x01,
    // field 2 (tx = b"tx") = 0x12 0x02 't' 'x'
    let tx_record_wire = [0x08u8, 0x01, 0x12, 0x02, b't', b'x'];
    let tx_record = TxRecord::decode(tx_record_wire.as_slice()).unwrap();
    assert_eq!(tx_record.action, i32::from(TxAction::Unmodified));
    assert_eq!(tx_record.tx, b"tx");
    assert!(tx_record.witness.is_empty());
    assert_eq!(tx_record.encode_to_vec(), tx_record_wire);

    // Block (empty legacy message): no field 6
    let block = Block::decode([].as_slice()).unwrap();
    assert!(block.witness_part_set_header.is_none());
    assert!(block.encode_to_vec().is_empty());

    // Proposal: field 2 (height = 7) = 0x10 0x07
    let proposal_wire = [0x10u8, 0x07];
    let proposal = Proposal::decode(proposal_wire.as_slice()).unwrap();
    assert_eq!(proposal.height, 7);
    assert!(proposal.witness_part_set_header.is_none());
    assert_eq!(proposal.encode_to_vec(), proposal_wire);

    // CanonicalProposal: field 7 (chain_id = "dash") = 0x3a 0x04 'd' 'a' 's' 'h'
    let canonical_wire = [0x3au8, 0x04, b'd', b'a', b's', b'h'];
    let canonical = CanonicalProposal::decode(canonical_wire.as_slice()).unwrap();
    assert_eq!(canonical.chain_id, "dash");
    assert!(canonical.witness_part_set_header.is_none());
    assert_eq!(canonical.encode_to_vec(), canonical_wire);
}

#[cfg(feature = "serde")]
mod serde_tests {
    use serde_json::json;
    use tenderdash_proto::{
        abci::{RequestCheckTx, RequestPrepareProposal, RequestProcessProposal, TxRecord},
        types::{
            Block, CanonicalPartSetHeader, CanonicalProposal, PartSetHeader, Proposal, WitnessData,
        },
    };

    #[test]
    fn legacy_json_without_witness_fields_deserializes() {
        let check_tx: RequestCheckTx = serde_json::from_str(r#"{"tx":[1,2],"type":0}"#).unwrap();
        assert_eq!(check_tx.tx, vec![1, 2]);
        assert!(check_tx.witness.is_empty());

        let tx_record: TxRecord = serde_json::from_str(r#"{"action":1,"tx":[3,4]}"#).unwrap();
        assert_eq!(tx_record.action, 1);
        assert_eq!(tx_record.tx, vec![3, 4]);
        assert!(tx_record.witness.is_empty());

        let prepare: RequestPrepareProposal = serde_json::from_str(
            r#"{
                "max_tx_bytes": 1024,
                "txs": [],
                "local_last_commit": null,
                "misbehavior": [],
                "height": 5,
                "time": null,
                "next_validators_hash": [],
                "round": 0,
                "core_chain_locked_height": 0,
                "proposer_pro_tx_hash": [],
                "proposed_app_version": 0,
                "version": null,
                "quorum_hash": []
            }"#,
        )
        .unwrap();
        assert_eq!(prepare.height, 5);
        assert!(prepare.witnesses.is_empty());
        assert_eq!(prepare.max_witness_bytes, 0);

        let process: RequestProcessProposal = serde_json::from_str(
            r#"{
                "txs": [],
                "proposed_last_commit": null,
                "misbehavior": [],
                "hash": [],
                "height": 6,
                "round": 0,
                "time": null,
                "next_validators_hash": [],
                "core_chain_locked_height": 0,
                "core_chain_lock_update": null,
                "proposer_pro_tx_hash": [],
                "proposed_app_version": 0,
                "version": null,
                "quorum_hash": []
            }"#,
        )
        .unwrap();
        assert_eq!(process.height, 6);
        assert!(process.witnesses.is_empty());
        assert!(!process.witnesses_omitted);
        assert!(process.witness_part_set_header.is_none());

        let witness_data: WitnessData = serde_json::from_str("{}").unwrap();
        assert!(witness_data.witnesses.is_empty());

        let block: Block = serde_json::from_str("{}").unwrap();
        assert!(block.witness_part_set_header.is_none());

        let block_with_witness: Block =
            serde_json::from_str(r#"{"witness_part_set_header":{"total":2,"hash":"AABB"}}"#)
                .unwrap();
        assert_eq!(
            block_with_witness.witness_part_set_header,
            Some(PartSetHeader {
                total: 2,
                hash: vec![0xaa, 0xbb],
            })
        );

        let proposal: Proposal = serde_json::from_str(
            r#"{
                "type": 32,
                "height": 7,
                "round": 0,
                "pol_round": -1,
                "block_id": null,
                "timestamp": null,
                "signature": [],
                "core_chain_locked_height": 0,
                "core_chain_lock_update": null
            }"#,
        )
        .unwrap();
        assert_eq!(proposal.height, 7);
        assert!(proposal.witness_part_set_header.is_none());

        let canonical: CanonicalProposal = serde_json::from_str(
            r#"{
                "type": 32,
                "height": 7,
                "round": 0,
                "pol_round": -1,
                "block_id": null,
                "timestamp": null,
                "chain_id": "dash"
            }"#,
        )
        .unwrap();
        assert_eq!(canonical.chain_id, "dash");
        assert!(canonical.witness_part_set_header.is_none());
    }

    #[test]
    fn populated_witness_fields_serde_shape() {
        let check_tx = RequestCheckTx {
            tx: vec![1, 2],
            r#type: 0,
            witness: vec![3, 4],
        };
        let value = serde_json::to_value(&check_tx).unwrap();
        assert_eq!(value["witness"], json!([3, 4]));
        assert_eq!(
            serde_json::from_value::<RequestCheckTx>(value).unwrap(),
            check_tx
        );

        let prepare = RequestPrepareProposal {
            witnesses: vec![vec![5, 6], Vec::new()],
            max_witness_bytes: 1_048_576,
            ..Default::default()
        };
        let value = serde_json::to_value(&prepare).unwrap();
        assert_eq!(value["witnesses"], json!([[5, 6], []]));
        assert_eq!(value["max_witness_bytes"], json!(1_048_576));
        assert_eq!(
            serde_json::from_value::<RequestPrepareProposal>(value).unwrap(),
            prepare
        );

        let process = RequestProcessProposal {
            witnesses: vec![vec![7, 8]],
            witnesses_omitted: true,
            witness_part_set_header: Some(PartSetHeader {
                total: 2,
                hash: vec![0xaa, 0xbb],
            }),
            ..Default::default()
        };
        let value = serde_json::to_value(&process).unwrap();
        assert_eq!(value["witnesses"], json!([[7, 8]]));
        assert_eq!(value["witnesses_omitted"], json!(true));
        assert_eq!(
            value["witness_part_set_header"],
            json!({"total": 2, "hash": "AABB"})
        );
        assert_eq!(
            serde_json::from_value::<RequestProcessProposal>(value).unwrap(),
            process
        );

        let tx_record = TxRecord {
            action: 1,
            tx: vec![9, 10],
            witness: vec![11, 12],
        };
        let value = serde_json::to_value(&tx_record).unwrap();
        assert_eq!(value["witness"], json!([11, 12]));
        assert_eq!(
            serde_json::from_value::<TxRecord>(value).unwrap(),
            tx_record
        );

        let witness_data = WitnessData {
            witnesses: vec![vec![13, 14], Vec::new()],
        };
        let value = serde_json::to_value(&witness_data).unwrap();
        assert_eq!(value["witnesses"], json!([[13, 14], []]));
        assert_eq!(
            serde_json::from_value::<WitnessData>(value).unwrap(),
            witness_data
        );

        let proposal = Proposal {
            height: 7,
            witness_part_set_header: Some(PartSetHeader {
                total: 3,
                hash: vec![0xcc, 0xdd],
            }),
            ..Default::default()
        };
        let value = serde_json::to_value(&proposal).unwrap();
        assert_eq!(
            value["witness_part_set_header"],
            json!({"total": 3, "hash": "CCDD"})
        );
        assert_eq!(serde_json::from_value::<Proposal>(value).unwrap(), proposal);

        let canonical = CanonicalProposal {
            chain_id: "dash".to_string(),
            witness_part_set_header: Some(CanonicalPartSetHeader {
                total: 4,
                hash: vec![0x11, 0x12],
            }),
            ..Default::default()
        };
        let value = serde_json::to_value(&canonical).unwrap();
        assert_eq!(
            value["witness_part_set_header"],
            json!({"total": 4, "hash": [17, 18]})
        );
        assert_eq!(
            serde_json::from_value::<CanonicalProposal>(value).unwrap(),
            canonical
        );
    }
}

#[test]
fn witness_fields_use_the_schema_tags() {
    // Each wire is a single new field encoded by hand: key = (tag << 3) | wire type.
    let psh = PartSetHeader {
        total: 1,
        hash: Vec::new(),
    };

    // RequestCheckTx.witness = 3
    let check_tx = RequestCheckTx::decode([0x1a, 0x01, 0x09].as_slice()).unwrap();
    assert_eq!(check_tx.witness, vec![9]);

    // RequestPrepareProposal.witnesses = 14, max_witness_bytes = 15
    let prepare =
        RequestPrepareProposal::decode([0x72, 0x01, 0x07, 0x78, 0x05].as_slice()).unwrap();
    assert_eq!(prepare.witnesses, vec![vec![7]]);
    assert_eq!(prepare.max_witness_bytes, 5);

    // RequestProcessProposal.witnesses = 15, witnesses_omitted = 16, witness_part_set_header = 17
    let process = RequestProcessProposal::decode(
        [
            0x7a, 0x01, 0x07, 0x80, 0x01, 0x01, 0x8a, 0x01, 0x02, 0x08, 0x01,
        ]
        .as_slice(),
    )
    .unwrap();
    assert_eq!(process.witnesses, vec![vec![7]]);
    assert!(process.witnesses_omitted);
    assert_eq!(process.witness_part_set_header, Some(psh.clone()));

    // TxRecord.witness = 3
    let record = TxRecord::decode([0x1a, 0x01, 0x09].as_slice()).unwrap();
    assert_eq!(record.witness, vec![9]);

    // Block.witness_part_set_header = 6
    let block = Block::decode([0x32, 0x02, 0x08, 0x01].as_slice()).unwrap();
    assert_eq!(block.witness_part_set_header, Some(psh.clone()));

    // Proposal.witness_part_set_header = 10
    let proposal = Proposal::decode([0x52, 0x02, 0x08, 0x01].as_slice()).unwrap();
    assert_eq!(proposal.witness_part_set_header, Some(psh));

    // CanonicalProposal.witness_part_set_header = 8
    let canonical = CanonicalProposal::decode([0x42, 0x02, 0x08, 0x01].as_slice()).unwrap();
    assert_eq!(
        canonical.witness_part_set_header,
        Some(CanonicalPartSetHeader {
            total: 1,
            hash: Vec::new()
        })
    );

    // WitnessData.witnesses = 1
    let data = WitnessData::decode([0x0a, 0x01, 0x07].as_slice()).unwrap();
    assert_eq!(data.witnesses, vec![vec![7]]);
}
