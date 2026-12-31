use super::config::PdConfig;

/// PD 分离模型：prefill/decode 分离时 TTFT 增加、TPOT 保持稳定。
pub struct PdModel {
    separated: bool,
}

impl PdModel {
    pub fn new(cfg: &PdConfig) -> Self {
        Self {
            separated: cfg.separated,
        }
    }

    pub fn ttft_adjust(&self, base: u64) -> u64 {
        if self.separated {
            base + base / 2
        } else {
            base
        }
    }

    pub fn tpot_adjust(&self, base: u64) -> u64 {
        if self.separated {
            base / 2
        } else {
            base
        }
    }
}
