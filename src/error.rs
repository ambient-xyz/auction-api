use num_enum::{IntoPrimitive, TryFromPrimitive};
use strum::{EnumMessage, IntoStaticStr};
use thiserror::Error;

macro_rules! define_auction_errors {
    ($(
        $(#[$doc:meta])*
        $variant:ident = $code:literal => $message:literal,
    )*) => {
        #[derive(
            Debug,
            Clone,
            Copy,
            PartialEq,
            Eq,
            Error,
            TryFromPrimitive,
            IntoPrimitive,
            IntoStaticStr,
            EnumMessage,
        )]
        #[repr(u32)]
        pub enum AuctionError {
            $(
                $(#[$doc])*
                #[error($message)]
                #[strum(message = $message)]
                $variant = $code,
            )*
        }
    };
}

define_auction_errors! {
    /// An unknown/unexpected error occurred
    Unknown = 0 => "Unknown auction error",
    /// The auction was in an unexpected state. This is likely a bug!
    UnexpectedState = 1 => "Auction state is invalid for this operation",
    /// The request was in an unexpected state.
    UnexpectedRequestState = 2 => "Request state is invalid for this operation",
    /// The bid account was in an unexpected state.
    UnexpectedBidState = 3 => "Bid state is invalid for this operation",
    /// The auction account is not expired
    AuctionNotExpired = 4 => "Auction has not expired",
    /// The balance in the auction account is incorrect.
    IncorrectBalance = 5 => "Auction balance is incorrect",
    /// Attempted to close an auction account with a non-zero balance.
    NonZeroBalance = 6 => "Account balance must be zero to close",
    /// Error communicating with Solana RPC client
    SolanaRpc = 7 => "Solana RPC request failed",
    /// Attempt to fetch an account failed
    AccountNotFound = 8 => "Account was not found",
    /// A programmer bug was encountered
    Bug = 9 => "Internal auction bug encountered",
    /// An invalid account pubkey was found
    InvalidAccountId = 10 => "Account pubkey is invalid",
    /// An incorrect auction account was found
    IncorrectAuction = 11 => "Auction account does not match request",
    /// Invalid auction status found for the instruction
    InvalidAuctionStatus = 12 => "Auction status is invalid for this instruction",
    /// The auction has been expired
    AuctionIsExpired = 13 => "Auction has expired",
    /// Invalid request account
    InvalidRequestId = 14 => "Request account is invalid",
    /// Invalid arguments were provided for opening a bundle escrow v2
    InvalidOpenBundleEscrowV2Args = 15 => "Open bundle escrow v2 arguments are invalid",
    /// The RequestBundle had an invalid state
    InvalidRequestBundleState = 16 => "Request bundle state is invalid",
    /// Appending a new JobRequest to an existing bundle failed
    UnableToAddNewJobReqToBundle = 17 => "Failed to append job request to bundle",
    /// A new bundle was not created, but there are more jobs in a bundle than allowed
    TooManyJobsInBundle = 18 => "Bundle already has the maximum number of jobs",
    /// Decoding the RequestBundle state failed.
    DecodeRequestBundleFailed = 19 => "Failed to decode request bundle",
    /// The pubkey provided for the next child bundle was wrong.
    IncorrectChildBundlePubkey = 20 => "Child bundle pubkey is incorrect",
    /// The pubkey provided for the next child auction was wrong.
    IncorrectChildAuctionPubkey = 21 => "Child auction pubkey is incorrect",
    /// Invalid bundle status found for the instruction
    InvalidBundleStatus = 22 => "Bundle status is invalid for this instruction",
    /// The bundle account is not expired
    BundleNotExpired = 23 => "Bundle has not expired",
    /// The RequestBundle had an invalid state
    InvalidChildRequestBundleState = 24 => "Child request bundle state is invalid",
    /// The verifier pubkey has not been assigned to the job/bundle
    VerifierNotAssigned = 25 => "Verifier is not assigned to this bundle",
    /// No bids were found on auction
    NoBidsFound = 26 => "No bids were found",
    /// Not enough child bundles were supplied
    NotEnoughBundleAuctionAccounts = 27 => "Not enough bundle auction accounts were provided",
    /// All supplied bundles were unable to fit the request
    FailedToFindAValidBundle = 28 => "No supplied bundle can accept the request",
    /// The bundle is not auctioned
    BundleNotAuctioned = 29 => "Bundle is not auctioned",
    /// An invalid bundle registry was found
    InvalidRegistry = 30 => "Bundle registry is invalid",
    /// The data account metadata is invalid
    InvalidMetadata = 31 => "Metadata account is invalid",
    /// The current latest Bundle can not get closed
    LatestBundleCanceled = 32 => "Latest bundle cannot be canceled",
    /// Not enough accounts were supplied
    NotEnoughAccounts = 33 => "Not enough accounts were provided",
    /// Invalid Config Account data was found
    InvalidConfigData = 34 => "Config account data is invalid",
    /// Illegal config account found
    IllegalConfigOwner = 35 => "Config account owner is invalid",
    /// Found an Invalid value for JobVerificationState
    InvalidJobVerificationState = 36 => "Job verification state is invalid",
    /// The token range is already verified
    AlreadyVerified = 37 => "Token range is already verified",
    /// The bundle escrow v2 account had an invalid state
    InvalidBundleEscrowV2State = 38 => "Bundle escrow v2 state is invalid",
    /// Invalid bundle escrow v2 status found for the instruction
    InvalidBundleEscrowV2Status = 39 => "Bundle escrow v2 status is invalid for this instruction",
    /// The provided coordinator does not match the stored coordinator
    InvalidCoordinator = 40 => "Coordinator does not match bundle escrow",
    /// The provided vote account does not match the expected node identity
    InvalidVoteAccount = 41 => "Vote account does not match the expected node identity",
    /// The winner can not be selected as a verifier
    WinnerCannotBeVerifier = 42 => "Winner cannot be selected as a verifier",
    /// Invalid verifier quorum provided for the bundle escrow v2 flow
    InvalidVerifierQuorum = 43 => "Verifier quorum is invalid",
    /// Missing or malformed Ed25519 verification instruction
    InvalidEd25519Instruction = 44 => "Ed25519 verification instruction is invalid",
    /// The requested reward has already been claimed
    RewardAlreadyClaimed = 45 => "Reward has already been claimed",
    /// The bundle escrow v2 result has not been posted yet
    ResultNotPosted = 46 => "Bundle escrow v2 result has not been posted",
    /// The bundle escrow v2 settlement has not been posted yet
    SettlementNotCommitted = 47 => "Bundle escrow v2 settlement has not been committed",
    /// The bundle escrow v2 has not reached the required deadline
    DeadlineNotReached = 48 => "Bundle escrow v2 deadline has not been reached",
    /// The bundle escrow v2 claim window is still open
    ClaimWindowStillOpen = 49 => "Bundle escrow v2 claim window is still open",
    /// The accepted output token count exceeds the posted output token count
    AcceptedOutputExceedsPosted = 50 => "Accepted output tokens exceed posted output tokens",
    /// The posted output token count exceeds the allowed maximum
    PostedOutputExceedsMax = 51 => "Posted output tokens exceed the allowed maximum",
    /// The authority is not allowed to post this result
    UnauthorizedResultPoster = 52 => "Authority is not allowed to post this result",
    /// The bundle escrow v2 payout exceeds the escrow balance
    InsufficientEscrowBalance = 53 => "Escrow balance is insufficient for payout",
    /// The bundle verifier page v2 account had an invalid state
    InvalidBundleVerifierPageV2State = 54 => "Bundle verifier page v2 state is invalid",
    /// Invalid config policy v2 account data was found
    InvalidConfigPolicyV2Data = 55 => "Config policy v2 account data is invalid",
    /// Illegal config policy v2 account found
    IllegalConfigPolicyV2Owner = 56 => "Config policy v2 account owner is invalid",
    /// The signer is not allowed to update config policy v2
    UnauthorizedConfigPolicyAuthority = 57 => "Authority is not allowed to update config policy v2",
    /// The configured account layout version is invalid or unsupported
    InvalidAccountLayoutVersion = 58 => "Configured account layout version is invalid or unsupported",
    /// The configured account layout version is not allowed for this authority
    UnauthorizedAccountLayoutVersion = 59 => "Authority is not allowed to use this account layout version",
    /// Invalid verifier count configured for the v2 flow
    InvalidVerifierCount = 60 => "Verifier count is invalid",
    /// Invalid tier config configured for the v2 flow
    InvalidTierConfig = 61 => "Tier config is invalid",
    /// The bundle escrow v2 settlement deadline has passed
    SettlementDeadlinePassed = 62 => "Settlement deadline has passed",
    /// The auction credits update exceeds the configured v2 maximum
    AuctionCreditsExceedMax = 63 => "Auction credits exceed the configured maximum",
    /// Invalid arguments were provided for initializing config policy v2
    InvalidConfigPolicyV2Args = 64 => "Config policy v2 init arguments are invalid",
    /// Invalid arguments were provided for committing auction settlement v2
    InvalidSettlementV2Args = 65 => "Auction settlement v2 arguments are invalid",
    /// The bundle escrow v2 result deadline has passed
    ResultDeadlinePassed = 66 => "Result deadline has passed",
    /// The bundle escrow v2 verification deadline has passed
    VerificationDeadlinePassed = 67 => "Verification deadline has passed",
    /// The bundle escrow v2 claim deadline has passed
    ClaimDeadlinePassed = 68 => "Claim deadline has passed",
    /// The provided winner node account does not match the stored winner
    InvalidWinnerNode = 69 => "Winner node account does not match bundle escrow",
    /// The provided refund recipient account does not match the stored refund recipient
    InvalidRefundRecipient = 70 => "Refund recipient account does not match bundle escrow",
    /// Invalid bundle verifier page v2 input was provided
    InvalidVerifierPageV2Input = 71 => "Bundle verifier page v2 input is invalid",
    /// Invalid verifier reward data was provided
    InvalidVerifierRewardV2 = 72 => "Verifier reward data is invalid",
    /// Invalid verification verdict was provided
    InvalidVerificationVerdict = 73 => "Verification verdict is invalid",
    /// Invalid posted result data was provided
    InvalidPostedResultV2 = 74 => "Posted result data is invalid",
    /// Invalid page-backed verification summary was provided
    InvalidVerifierPagesSummary = 75 => "Page-backed verification summary is invalid",
    /// The bundle verification dispute v2 account had an invalid state
    InvalidBundleVerificationDisputeV2State = 76 => "Bundle verification dispute v2 state is invalid",
    /// Invalid bundle verification dispute kind was provided
    InvalidBundleVerificationDisputeV2Kind = 77 => "Bundle verification dispute v2 kind is invalid",
    /// The bundle verification dispute window is not open
    VerificationDisputeWindowClosed = 78 => "Verification dispute window is not open",
    /// Verifier selection is pending and blocks this instruction
    VerifierSelectionPending = 79 => "Verifier selection is pending",
    /// Invalid verifier selection account list was provided
    InvalidVerifierSelectionAccounts = 80 => "Verifier selection account list is invalid",
    /// Too few eligible verifiers remain for the full committee.
    InsufficientEligibleVerifiers = 81 => "Insufficient eligible verifiers",
    /// The replay settings do not satisfy the policy.
    InvalidReplayPolicy = 82 => "Exact-replay policy is invalid",
    /// The anchor account or its arguments are invalid.
    InvalidReplayAnchor = 83 => "Replay anchor is invalid",
    /// The anchor must follow the latest span.
    ReplayAnchorOutOfOrder = 84 => "Replay anchor must follow the latest anchored span",
    /// The account status after execution does not match the expected status.
    PostconditionStatusTransition = 9000 => "Account status does not match the expected status",
    /// The account owner, size, or data layout after execution is invalid.
    PostconditionAccountShape = 9001 => "Account owner, size, or data layout is invalid",
    /// The lamport balance changed by an unexpected amount.
    PostconditionLamportDelta = 9002 => "Lamport balance changed by an unexpected amount",
    /// The account balance after execution is below its required minimum.
    PostconditionRentFloor = 9003 => "Account balance is below the required minimum",
    /// The escrow balance after execution cannot cover rent and outstanding payouts.
    PostconditionEscrowSolvency = 9004 => "Escrow cannot cover rent and outstanding payouts",
    /// The account data does not record the expected instruction result.
    PostconditionRecordedEffect = 9005 => "Account data does not record the expected result",
    /// The token mint or token account after execution does not match the expected result.
    PostconditionTokenDelta = 9006 => "Token mint or account does not match the expected result",
    /// The instruction did not create or close the account as expected.
    PostconditionAccountLifecycle = 9007 => "Instruction did not create or close the account as expected",
}

impl AuctionError {
    pub fn code(&self) -> u32 {
        u32::from(*self)
    }

    pub fn name(&self) -> &'static str {
        self.into()
    }

    pub fn message(&self) -> &'static str {
        self.get_message().unwrap_or_default()
    }

    pub fn try_from_code(code: u32) -> Result<Self, u32> {
        Self::try_from(code).map_err(|_| code)
    }

    pub fn describe_code(code: u32) -> Option<&'static str> {
        Self::try_from_code(code).ok().map(|error| error.message())
    }
}
