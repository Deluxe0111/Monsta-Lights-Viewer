//! Mesh joint overrides, following LLVOAvatar::addAttachmentOverridesForObject
//! (indra/newview/llvoavatar.cpp), LLVector3OverrideMap (lljoint.cpp) and
//! LLAvatarAppearance::hasPelvisFixup (llavatarappearance.cpp), originally LGPL 2.1.

use crate::motion::Rig;
use aurora_assets::SkinInfo;
use glam::Vec3;
use uuid::Uuid;

#[derive(Clone)]
pub(crate) struct JointOverrides {
    positions: Vec<Option<(Uuid, Vec3)>>,
    // Scale overrides are independent: a losing position override can still
    // lock the scale. Every such override requests the skeleton's default.
    lock_scale: Vec<bool>,
    pelvis_fixup: Option<(Uuid, f32)>,
}

impl JointOverrides {
    pub fn new(rig: &Rig) -> Self {
        Self {
            positions: vec![None; rig.len()],
            lock_scale: vec![false; rig.len()],
            pelvis_fixup: None,
        }
    }

    pub fn add(&mut self, rig: &Rig, mesh: Uuid, skin: &SkinInfo) {
        if mesh.is_nil() || skin.alt_inverse_bind.is_empty() || skin.alt_inverse_bind.len() != skin.joint_names.len() {
            return;
        }
        for (name, matrix) in skin.joint_names.iter().zip(&skin.alt_inverse_bind) {
            let Some(&joint) = rig.names.get(name) else { continue };
            let position = matrix.w_axis.truncate();
            // LLJoint::aboveJointPosThreshold: strictly more than 0.1 mm
            // from the XML default, including mPelvis (not the shaped rest).
            const THRESHOLD: f32 = 0.0001;
            if !position.is_finite() || position.length_squared()>4. || (position - rig.local_pos[joint]).length_squared() <= THRESHOLD * THRESHOLD {
                continue;
            }
            let active = &mut self.positions[joint];
            if active.is_none_or(|(id, _)| mesh >= id) {
                *active = Some((mesh, position));
            }
            self.lock_scale[joint] |= skin.lock_scale_if_joint_position;
        }
        if skin.pelvis_offset.is_finite() && skin.pelvis_offset.abs()<=2. && skin.pelvis_offset != 0.0 && self.pelvis_fixup.is_none_or(|(id, _)| mesh >= id) {
            self.pelvis_fixup = Some((mesh, skin.pelvis_offset));
        }
    }

    pub fn apply(&self, rig: &Rig, positions: &mut [Vec3], scales: &mut [Vec3]) {
        for (joint, active) in self.positions.iter().enumerate() {
            if let Some((_, position)) = active {
                // Legacy's pelvis is relative to mRoot, initially zero.
                // Our matrices use feet-origin skeleton space instead.
                positions[joint] = *position + if joint == rig.pelvis { rig.local_pos[joint] } else { Vec3::ZERO };
            }
            if self.lock_scale[joint] {
                scales[joint] = rig.scale[joint];
            }
        }
    }

    pub fn pelvis_fixup(&self) -> f32 {
        self.pelvis_fixup.map_or(0.0, |(_, offset)| offset)
    }
}

