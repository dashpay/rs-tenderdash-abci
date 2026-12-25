use prost::Message;
use tenderdash_proto::{
    abci::{
        RequestPrepareProposal, RequestProcessProposal, ResponseInfo, ResponsePrepareProposal,
        ResponseProcessProposal,
    },
    types::{Block, BlockSeed},
};

fn round_trip<M: Message + Default + PartialEq + std::fmt::Debug>(message: M) {
    let decoded = M::decode(message.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, message);
}

#[test]
fn block_seed_fields_round_trip() {
    round_trip(RequestPrepareProposal {
        last_block_seed: vec![7; 96],
        ..Default::default()
    });
    round_trip(RequestProcessProposal {
        last_block_seed: vec![7; 96],
        ..Default::default()
    });
    round_trip(ResponsePrepareProposal {
        seed_required: true,
        ..Default::default()
    });
    round_trip(ResponseProcessProposal {
        seed_required: true,
        ..Default::default()
    });
    round_trip(ResponseInfo {
        last_block_seed_required: true,
        ..Default::default()
    });
    round_trip(Block {
        last_block_seed: Some(BlockSeed {
            height: 41,
            signature: vec![7; 96],
        }),
        ..Default::default()
    });
}

/// JSON written before consensus version 4 lacks the fields.
#[cfg(feature = "serde")]
#[test]
fn legacy_json_without_seed_fields_deserializes() {
    fn without<M>(message: &M, field: &str) -> M
    where
        M: serde::Serialize + serde::de::DeserializeOwned,
    {
        let mut value = serde_json::to_value(message).unwrap();
        let fields = value.as_object_mut().unwrap();
        assert!(fields.remove(field).is_some(), "{field}");
        serde_json::from_value(value).unwrap()
    }

    let prepare = RequestPrepareProposal::default();
    assert_eq!(without(&prepare, "last_block_seed"), prepare);
    let process = RequestProcessProposal::default();
    assert_eq!(without(&process, "last_block_seed"), process);
    let prepared = ResponsePrepareProposal::default();
    assert_eq!(without(&prepared, "seed_required"), prepared);
    let processed = ResponseProcessProposal::default();
    assert_eq!(without(&processed, "seed_required"), processed);
    let info = ResponseInfo::default();
    assert_eq!(without(&info, "last_block_seed_required"), info);
}
