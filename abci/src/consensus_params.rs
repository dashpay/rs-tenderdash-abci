//! Canonical `HashedParamsV2` encoding and SHA-256 commitment for consensus version 3 parameters.

use tenderdash_proto::{
    google::protobuf::Duration,
    prost::Message,
    types::{ConsensusParams, HashedParamsV2, version_params::ConsensusVersion},
};

/// Domain-separation prefix (`ASCII("tenderdash/consensus-params/v2") || 0x00`) prepended to the canonical snapshot bytes before hashing.
pub const HASHED_PARAMS_V2_DOMAIN: &[u8] = b"tenderdash/consensus-params/v2\0";

const DEFAULT_PROPOSER_HEARTBEAT_NS: i64 = 1_000_000_000;
const DEFAULT_PROPOSER_SILENCE_NS: i64 = 5_000_000_000;
const PROPOSER_SILENCE_HEARTBEATS: i64 = 5;
const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// Errors returned when `ConsensusParams` cannot be encoded or hashed as `HashedParamsV2`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HashedParamsError {
    /// The consensus version has no `HashedParamsV2` commitment rule (below 3 or undefined).
    #[error("consensus version {0} has no HashedParamsV2 commitment rule")]
    UnsupportedConsensusVersion(i32),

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
/// Performs no completeness check on `params`: omitted groups or fields default to zero,
/// except the proposer liveness pair whose effective defaults are derived per Tenderdash's
/// `TimeoutParamsOrDefaults`.
pub fn hashed_params_v2_encode(params: &ConsensusParams) -> Result<Vec<u8>, HashedParamsError> {
    let snapshot = build_snapshot(params)?;
    Ok(snapshot.encode_to_vec())
}

/// Compute `SHA256(HASHED_PARAMS_V2_DOMAIN || hashed_params_v2_encode(params))`.
pub fn hashed_params_v2_hash(params: &ConsensusParams) -> Result<[u8; 32], HashedParamsError> {
    let encoded = hashed_params_v2_encode(params)?;
    let mut preimage = Vec::with_capacity(HASHED_PARAMS_V2_DOMAIN.len() + encoded.len());
    preimage.extend_from_slice(HASHED_PARAMS_V2_DOMAIN);
    preimage.extend_from_slice(&encoded);
    Ok(lhash::sha256(&preimage))
}

fn build_snapshot(params: &ConsensusParams) -> Result<HashedParamsV2, HashedParamsError> {
    let consensus_version = params.version.map_or(0, |v| v.consensus_version);
    if consensus_version != ConsensusVersion::ConsensusVersion3 as i32 {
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

    let raw_heartbeat_ns = duration_to_nanos(
        timeout.and_then(|t| t.proposer_heartbeat.as_ref()),
        "timeout.proposer_heartbeat",
    )?;
    let raw_silence_ns = duration_to_nanos(
        timeout.and_then(|t| t.proposer_silence.as_ref()),
        "timeout.proposer_silence",
    )?;
    let (timeout_proposer_heartbeat_ns, timeout_proposer_silence_ns) =
        effective_liveness_pair(raw_heartbeat_ns, raw_silence_ns);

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
        validator_voting_power_threshold: validator.and_then(|v| v.voting_power_threshold),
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

fn effective_liveness_pair(heartbeat_ns: i64, silence_ns: i64) -> (i64, i64) {
    match (heartbeat_ns, silence_ns) {
        (0, 0) => (DEFAULT_PROPOSER_HEARTBEAT_NS, DEFAULT_PROPOSER_SILENCE_NS),
        (0, silence) => (
            DEFAULT_PROPOSER_HEARTBEAT_NS.min(silence / PROPOSER_SILENCE_HEARTBEATS),
            silence,
        ),
        // Saturates above `i64::MAX / 5` and wraps below, like Tenderdash's `TimeoutParamsOrDefaults`.
        (heartbeat, 0) => (
            heartbeat,
            if heartbeat > i64::MAX / PROPOSER_SILENCE_HEARTBEATS {
                i64::MAX
            } else {
                DEFAULT_PROPOSER_SILENCE_NS.max(heartbeat.wrapping_mul(PROPOSER_SILENCE_HEARTBEATS))
            },
        ),
        pair => pair,
    }
}
