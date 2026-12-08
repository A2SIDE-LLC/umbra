//! (v3) 모드 모델·치장 붙이기·스킨·커스텀 엔티티 모델 — docs/lanes/mods-v3-abi.md §1 ModelFileV1·§2. 그리기 전용.
//!
//! 모델 파일은 큐브 목록 JSON (정품 ModelRenderer/ModelBox 와 같은 픽셀 단위, 회전은 **도**):
//! ```json
//! {"v":1,"tex":[64,32],"cubes":[{"from":[-4,-8,-4],"size":[8,8,8],"uv":[0,0],"pivot":[0,0,0],"rot":[0,0,0],"mirror":false}]}
//! ```
//! 한도: 큐브 2048개, `size` 각 변 0..=256, JSON 256 KiB, `tex` 각 변 1..=512.
//! 파일을 그대로 `include_bytes!` 해서 [`load`] 해도 되고, [`Model`] 로 만들어도 된다.
use crate::json::Writer;
use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;

/// 큐브 하나.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cube {
    pub from: [f32; 3],
    pub size: [f32; 3],
    pub uv: [u16; 2],
    pub pivot: [f32; 3],
    /// 도.
    pub rot: [f32; 3],
    pub mirror: bool,
}

impl Cube {
    pub fn new(from: [f32; 3], size: [f32; 3], uv: [u16; 2]) -> Self {
        Cube { from, size, uv, pivot: [0.0; 3], rot: [0.0; 3], mirror: false }
    }
    pub fn rotated(mut self, pivot: [f32; 3], rot_deg: [f32; 3]) -> Self {
        self.pivot = pivot;
        self.rot = rot_deg;
        self
    }
    pub fn mirrored(mut self) -> Self {
        self.mirror = true;
        self
    }
}

/// ModelFileV1.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub tex: [u16; 2],
    pub cubes: Vec<Cube>,
}

pub const MAX_CUBES: usize = 2048;
pub const MAX_JSON: usize = 256 * 1024;

impl Model {
    pub fn new(tex_w: u16, tex_h: u16) -> Self {
        Model { tex: [tex_w, tex_h], cubes: Vec::new() }
    }

    pub fn cube(&mut self, c: Cube) -> &mut Self {
        self.cubes.push(c);
        self
    }

    pub fn to_json(&self) -> String {
        let mut w = Writer::new();
        w.obj().key("v").int(1).key("tex").arr().int(self.tex[0] as i64).int(self.tex[1] as i64).end_arr();
        w.key("cubes").arr();
        let v3 = |w: &mut Writer, k: &str, v: [f32; 3]| {
            w.key(k).arr().num(v[0]).num(v[1]).num(v[2]).end_arr();
        };
        for c in &self.cubes {
            w.obj();
            v3(&mut w, "from", c.from);
            v3(&mut w, "size", c.size);
            w.key("uv").arr().int(c.uv[0] as i64).int(c.uv[1] as i64).end_arr();
            v3(&mut w, "pivot", c.pivot);
            v3(&mut w, "rot", c.rot);
            w.key("mirror").bool(c.mirror).end_obj();
        }
        w.end_arr().end_obj();
        w.finish()
    }

    /// 호스트에 올린다 (`tex` = `hud::image_load` 핸들).
    pub fn load(&self, tex: i32) -> Option<i32> {
        load(self.to_json().as_bytes(), tex)
    }
}

/// ModelFileV1 JSON 바이트를 올린다. 실패(형식·한도)면 `None`.
pub fn load(json: &[u8], tex: i32) -> Option<i32> {
    let h = unsafe { sys::model_load(json.as_ptr() as u32, json.len() as u32, tex) };
    (h >= 0).then_some(h)
}

/// 모델 해제 (붙인 치장도 떼어진다).
pub fn free(h: i32) {
    unsafe { sys::model_free(h) }
}

/// 붙일 자리: 위치(픽셀)·회전(**도**)·배율(0.1..=4 로 잘림).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub offset: [f32; 3],
    pub rot: [f32; 3],
    pub scale: f32,
}

impl Default for Place {
    fn default() -> Self {
        Place { offset: [0.0; 3], rot: [0.0; 3], scale: 1.0 }
    }
}

/// 엔티티 `entity` 의 뼈(`pose::bone::*`)에 모델 붙이기 = 치장. 붙인 모델은 그 뼈 자세를 따른다.
pub fn attach(entity: i32, bone: i32, model: i32, at: Place) -> Option<i32> {
    let [ox, oy, oz] = at.offset;
    let [rx, ry, rz] = at.rot;
    let h = unsafe { sys::attach(entity, bone, model, ox, oy, oz, rx, ry, rz, at.scale) };
    (h >= 0).then_some(h)
}

pub fn detach(h: i32) {
    unsafe { sys::detach(h) }
}

/// [`skin_override`] 종류.
pub mod skin {
    pub const SKIN: i32 = 0;
    pub const CAPE: i32 = 1;
}

/// **내** 스킨·망토 교체 (`tex` = `hud::image_load` 핸들, `None` = 정품 복구). 남의 것은 v3 에 없다.
pub fn skin_override(kind: i32, tex: Option<i32>) -> bool {
    unsafe { sys::skin_override(kind, tex.unwrap_or(-1)) == 0 }
}

/// 커스텀 엔티티 종류(서버가 알려 준 번호)를 그릴 모델. `None` 은 해제.
pub fn entity_model(kind: i32, model: Option<i32>) -> bool {
    unsafe { sys::entity_model(kind, model.unwrap_or(-1)) == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{parse, Json};

    #[test]
    fn 모델_json() {
        let mut m = Model::new(64, 32);
        m.cube(Cube::new([-5.0, 0.0, -1.0], [10.0, 16.0, 1.0], [0, 0]).rotated([0.0, 0.0, 0.0], [10.5, 0.0, -0.25]).mirrored());
        let s = m.to_json();
        assert_eq!(
            s,
            r#"{"v":1,"tex":[64,32],"cubes":[{"from":[-5,0,-1],"size":[10,16,1],"uv":[0,0],"pivot":[0,0,0],"rot":[10.5,0,-0.25],"mirror":true}]}"#
        );
        let j = parse(&s).unwrap();
        let c = &j.get("cubes").unwrap().as_arr()[0];
        assert_eq!(c.get("rot").unwrap().as_arr()[2].as_f64(), Some(-0.25));
        assert_eq!(c.get("mirror"), Some(&Json::Bool(true)));
    }
}
