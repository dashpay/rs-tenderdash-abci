//! Canonical `HashedParamsV2` encoding and SHA-256 commitment for consensus parameters from version 3 on.

use tenderdash_proto::{
    google::protobuf::Duration,
    prost::Message,
    types::{ConsensusParams, HashedParamsV2, version_params::ConsensusVersion},
};

/// Domain-separation prefix (`ASCII("tenderdash/consensus-params/v2") || 0x00`) prepended to the canonical snapshot bytes before hashing.
pub const HASHED_PARAMS_V2_DOMAIN: &[u8] = b"tenderdash/consensus-params/v2\0";

const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// Errors returned when `ConsensusParams` cannot be encoded or hashed as `HashedParamsV2`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HashedParamsError {
    /// The consensus version has no `HashedParamsV2` commitment rule (below 3, or unknown to this crate).
    #[error("consensus version {0} has no HashedParamsV2 commitment rule")]
    UnsupportedConsensusVersion(i32),

    /// Both proposer liveness timeouts must be explicitly set and positive from consensus version 3 on.
    #[error(
        "timeout.proposer_heartbeat ({heartbeat_ns}ns) and timeout.proposer_silence ({silence_ns}ns) must both be positive for HashedParamsV2"
    )]
    NonPositiveProposerLiveness {
        /// Parsed `timeout.proposer_heartbeat` duration in nanoseconds (`0` when omitted).
        heartbeat_ns: i64,
        /// Parsed `timeout.proposer_silence` duration in nanoseconds (`0` when omitted).
        silence_ns: i64,
    },

    /// A protobuf `Duration` field has out-of-range nanos or mismatched signs between seconds and nanos.
    #[error("invalid duration in {field} (seconds={seconds}, nanos={nanos})")]
    InvalidDuration {
        /// Dotted field path of the offending duration.
        field: &'static str,
        /// Duration seconds component.
        seconds: i64,
        /// Duration nanoseconds component.
        nanos: i32,
    },

    /// A protobuf `Duration` field exceeds the signed 64-bit nanosecond range required by `HashedParamsV2`.
    #[error("duration in {field} exceeds i64 nanosecond range (seconds={seconds}, nanos={nanos})")]
    DurationOutOfRange {
        /// Dotted field path of the offending duration.
        field: &'static str,
        /// Duration seconds component.
        seconds: i64,
        /// Duration nanoseconds component.
        nanos: i32,
    },
}

/// Encode `params` into the canonical `HashedParamsV2` protobuf bytes.
///
/// Callers must pass Tenderdash's resolved effective parameters (for example,
/// from `RequestInitChain.consensus_params`). Tenderdash's genesis decoder
/// (`genesisConsensusParams`) applies the presence rule: an omitted or `null`
/// group takes its default; a stated group replaces its default (so omitted
/// `block`, `evidence`, `abci`, `version` members and `validator.pub_key_types`
/// are zero); omitted `synchrony` and `timeout` durations and
/// `validator.threshold` keep their defaults even inside a stated group.
/// Because `tenderdash-proto`'s serde deserializer does not fill those defaults,
/// hashing raw genesis JSON that omits any group or any `synchrony`/`timeout`
/// duration will differ from Tenderdash's `ConsensusHash`.
///
/// Rejects unsupported consensus versions, invalid or out-of-range durations, and
/// omitted or non-positive `timeout.proposer_heartbeat` / `timeout.proposer_silence`.
/// Other omitted groups or fields default to zero, and both `None` and `Some(0)` for
/// `validator.voting_power_threshold` map to `0` (quorum default, omitted from the
/// canonical encoding).
pub fn hashed_params_v2_encode(params: &ConsensusParams) -> Result<Vec<u8>, HashedParamsError> {
    let snapshot = build_snapshot(params)?;
    Ok(snapshot.encode_to_vec())
}

/// Compute `SHA256(HASHED_PARAMS_V2_DOMAIN || hashed_params_v2_encode(params))`.
///
/// Like [`hashed_params_v2_encode`], expects Tenderdash's resolved effective
/// parameters (with any omitted groups and omitted `synchrony`/`timeout`
/// durations already filled in per Tenderdash's genesis presence rule), since
/// `tenderdash-proto`'s serde deserializer does not fill defaults.
pub fn hashed_params_v2_hash(params: &ConsensusParams) -> Result<[u8; 32], HashedParamsError> {
    let encoded = hashed_params_v2_encode(params)?;
    let mut preimage = Vec::with_capacity(HASHED_PARAMS_V2_DOMAIN.len() + encoded.len());
    preimage.extend_from_slice(HASHED_PARAMS_V2_DOMAIN);
    preimage.extend_from_slice(&encoded);
    Ok(lhash::sha256(&preimage))
}

fn build_snapshot(params: &ConsensusParams) -> Result<HashedParamsV2, HashedParamsError> {
    let consensus_version = params.version.map_or(0, |v| v.consensus_version);
    if !matches!(
        ConsensusVersion::try_from(consensus_version),
        Ok(ConsensusVersion::ConsensusVersion3 | ConsensusVersion::ConsensusVersion4)
    ) {
        return Err(HashedParamsError::UnsupportedConsensusVersion(
            consensus_version,
        ));
    }

    let block = params.block.as_ref();
    let evidence = params.evidence.as_ref();
    let validator = params.validator.as_ref();
    let synchrony = params.synchrony.as_ref();
    let timeout = params.timeout.as_ref();
    let abci = params.abci.as_ref();

    let timeout_proposer_heartbeat_ns = duration_to_nanos(
        timeout.and_then(|t| t.proposer_heartbeat.as_ref()),
        "timeout.proposer_heartbeat",
    )?;
    let timeout_proposer_silence_ns = duration_to_nanos(
        timeout.and_then(|t| t.proposer_silence.as_ref()),
        "timeout.proposer_silence",
    )?;
    if timeout_proposer_heartbeat_ns <= 0 || timeout_proposer_silence_ns <= 0 {
        return Err(HashedParamsError::NonPositiveProposerLiveness {
            heartbeat_ns: timeout_proposer_heartbeat_ns,
            silence_ns: timeout_proposer_silence_ns,
        });
    }

    Ok(HashedParamsV2 {
        consensus_version,
        block_max_bytes: block.map_or(0, |b| b.max_bytes),
        block_max_gas: block.map_or(0, |b| b.max_gas),
        evidence_max_age_num_blocks: evidence.map_or(0, |e| e.max_age_num_blocks),
        evidence_max_age_duration_ns: duration_to_nanos(
            evidence.and_then(|e| e.max_age_duration.as_ref()),
            "evidence.max_age_duration",
        )?,
        evidence_max_bytes: evidence.map_or(0, |e| e.max_bytes),
        validator_pub_key_types: validator
            .map(|v| v.pub_key_types.clone())
            .unwrap_or_default(),
        validator_voting_power_threshold: validator
            .and_then(|v| v.voting_power_threshold)
            .unwrap_or(0),
        synchrony_message_delay_ns: duration_to_nanos(
            synchrony.and_then(|s| s.message_delay.as_ref()),
            "synchrony.message_delay",
        )?,
        synchrony_precision_ns: duration_to_nanos(
            synchrony.and_then(|s| s.precision.as_ref()),
            "synchrony.precision",
        )?,
        timeout_propose_ns: duration_to_nanos(
            timeout.and_then(|t| t.propose.as_ref()),
            "timeout.propose",
        )?,
        timeout_propose_delta_ns: duration_to_nanos(
            timeout.and_then(|t| t.propose_delta.as_ref()),
            "timeout.propose_delta",
        )?,
        timeout_vote_ns: duration_to_nanos(timeout.and_then(|t| t.vote.as_ref()), "timeout.vote")?,
        timeout_vote_delta_ns: duration_to_nanos(
            timeout.and_then(|t| t.vote_delta.as_ref()),
            "timeout.vote_delta",
        )?,
        abci_recheck_tx: abci.is_some_and(|a| a.recheck_tx),
        timeout_proposer_heartbeat_ns,
        timeout_proposer_silence_ns,
        block_max_witness_bytes: block.map_or(0, |b| b.max_witness_bytes),
        block_witness_retention: block.map_or(0, |b| b.witness_retention),
    })
}

fn duration_to_nanos(
    duration: Option<&Duration>,
    field: &'static str,
) -> Result<i64, HashedParamsError> {
    let Some(duration) = duration else {
        return Ok(0);
    };
    if !(-999_999_999..=999_999_999).contains(&duration.nanos)
        || (duration.seconds != 0
            && duration.nanos != 0
            && (duration.seconds > 0) != (duration.nanos > 0))
    {
        return Err(HashedParamsError::InvalidDuration {
            field,
            seconds: duration.seconds,
            nanos: duration.nanos,
        });
    }
    let total = i128::from(duration.seconds) * NANOS_PER_SECOND + i128::from(duration.nanos);
    i64::try_from(total).map_err(|_| HashedParamsError::DurationOutOfRange {
        field,
        seconds: duration.seconds,
        nanos: duration.nanos,
    })
}
