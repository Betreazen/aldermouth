//! Перевод типов Godot ↔ ядро.

use godot::prelude::*;
use stealth_core::glam::Vec3;

pub fn to_vec3(v: Vector3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

pub fn to_vector3(v: Vec3) -> Vector3 {
    Vector3::new(v.x, v.y, v.z)
}
