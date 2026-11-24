mod registry;

pub(crate) use registry::forget_peer_profile;
#[cfg(test)]
pub(crate) use registry::webrtc_profile;
pub use registry::FeatureRegistry;
#[cfg(test)]
pub(crate) use registry::REMOVED_TYPES;
pub(crate) use registry::{
    handover_list_is_consistent, has_peer_profile, is_webrtc_feature, peer_accepts,
    peer_has_capability, peer_sends, record_peer_profile, webrtc_capabilities,
};
