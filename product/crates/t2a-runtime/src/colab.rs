use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use t2a_ir::gold_fixtures;
use t2a_types::{
    ComputeOffload, ComputeOffloadRequest, ComputeOffloadResult, ComputeTier, SsaaFactor, T2aError,
    T2aResult, TextureResolution,
};

pub const COLAB_PROJECT_NAME: &str = "threejs-code-gfx-converted";
pub const COLAB_SHARED_OUTBOX: &str = r"G:\T3Projects\_colab-shared\outbox\threejs-code-gfx-converted";
pub const COLAB_MAX_TIMEOUT_SEC: u32 = 3600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColabBatchScriptRequest {
    pub gpu: String,
    #[serde(default)]
    pub fixtures: Vec<String>,
    #[serde(default)]
    pub resolution: Option<TextureResolution>,
    #[serde(default)]
    pub ssaa_factor: Option<SsaaFactor>,
    #[serde(default)]
    pub bake_ao: bool,
    #[serde(default)]
    pub timeout_sec: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColabBatchScriptOutput {
    pub gpu: String,
    pub tier: ComputeTier,
    pub timeout_sec: u32,
    pub fixtures: Vec<String>,
    pub command: String,
    pub powershell_script: String,
    pub python_script: String,
    pub outbox_path: String,
    pub estimated_cu_per_hour: f64,
}

#[derive(Debug, Clone, Default)]
pub struct ColabOffloadAdapter {
    pub runner_path: Option<PathBuf>,
}

pub fn parse_colab_gpu(raw: &str) -> T2aResult<(ComputeTier, &'static str, f64)> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "CPU" => Ok((ComputeTier::ColabCpu, "cpu", 0.1)),
        "T4" => Ok((ComputeTier::ColabT4, "T4", 1.5)),
        "L4" => Ok((ComputeTier::ColabL4, "L4", 4.0)),
        "G4" => Ok((ComputeTier::ColabG4, "G4", 8.5)),
        "A100" | "H100" => Err(T2aError::Validation(format!(
            "Colab tier '{raw}' is blocked by colab-blackwell-compute policy; use cpu|T4|L4|G4"
        ))),
        other => Err(T2aError::Validation(format!(
            "unsupported Colab GPU tier '{other}'; expected cpu|T4|L4|G4"
        ))),
    }
}

pub fn tier_to_gpu_flag(tier: ComputeTier) -> T2aResult<(&'static str, f64)> {
    match tier {
        ComputeTier::ColabCpu => Ok(("cpu", 0.1)),
        ComputeTier::ColabT4 => Ok(("T4", 1.5)),
        ComputeTier::ColabL4 => Ok(("L4", 4.0)),
        ComputeTier::ColabG4 => Ok(("G4", 8.5)),
        other => Err(T2aError::Validation(format!(
            "ComputeTier {other:?} is not a valid Colab ephemeral offload tier"
        ))),
    }
}

fn discover_colab_safe_run(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    if let Ok(env_p) = env::var("T2A_COLAB_SAFE_RUN") {
        let p = PathBuf::from(env_p.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let path_var = env::var_os("PATH")?;
    let names: &[&str] = if cfg!(windows) {
        &["colab-safe-run.ps1", "colab-safe-run.cmd", "colab-safe-run.exe", "colab-safe-run"]
    } else {
        &["colab-safe-run"]
    };
    for dir in env::split_paths(&path_var) {
        for name in names {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn reject_forbidden_colab_args(args: &[String]) -> T2aResult<()> {
    for arg in args {
        let low = arg.to_ascii_lowercase();
        if low == "--keep"
            || low.contains("drivemount")
            || low.contains("tunnel")
            || low.contains("ngrok")
            || low.contains("cloudflared")
            || low == "serve"
        {
            return Err(T2aError::Validation(format!(
                "forbidden Colab offload flag or mode '{arg}' violates colab_guard policy"
            )));
        }
    }
    Ok(())
}

impl ColabOffloadAdapter {
    pub fn new(runner_path: Option<PathBuf>) -> Self {
        Self { runner_path }
    }

    pub fn generate_batch_script(
        &self,
        req: &ColabBatchScriptRequest,
    ) -> T2aResult<ColabBatchScriptOutput> {
        let (tier, gpu_flag, cu_hr) = parse_colab_gpu(&req.gpu)?;
        let timeout_sec = req.timeout_sec.unwrap_or(1800).clamp(60, COLAB_MAX_TIMEOUT_SEC);
        let res = req.resolution.unwrap_or(TextureResolution::Res2048).pixels();
        let ssaa = req.ssaa_factor.unwrap_or(SsaaFactor::X2).multiplier();
        let fixtures = if req.fixtures.is_empty() {
            gold_fixtures().into_iter().map(|f| f.id).collect()
        } else {
            req.fixtures.clone()
        };
        for f in &fixtures {
            if f.is_empty()
                || !f
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return Err(T2aError::Validation(format!(
                    "invalid fixture identifier '{f}' in Colab batch request"
                )));
            }
        }
        let fixtures_csv = fixtures.join(",");
        let ao_flag = if req.bake_ao { " --bake-ao" } else { "" };
        let command = format!(
            "colab-safe-run -Gpu {gpu_flag} -Timeout {timeout_sec} colab_batch_job.py --fixtures {fixtures_csv} --res {res} --ssaa {ssaa}{ao_flag}"
        );

        let powershell_script = format!(
            "$ErrorActionPreference = 'Stop'\n\
             $env:COLAB_PROJECT = '{COLAB_PROJECT_NAME}'\n\
             $ScriptPath = Join-Path $PSScriptRoot 'colab_batch_job.py'\n\
             & colab-safe-run -Gpu {gpu_flag} -Timeout {timeout_sec} $ScriptPath --fixtures '{fixtures_csv}' --res {res} --ssaa {ssaa}{ao_flag}\n\
             if ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}\n"
        );

        let python_script = format!(
            "import argparse\n\
             import json\n\
             import os\n\
             import subprocess\n\
             import sys\n\
             from pathlib import Path\n\
             \n\
             def main() -> int:\n\
                 ap = argparse.ArgumentParser(prog='colab_batch_job.py')\n\
                 ap.add_argument('--fixtures', default='{fixtures_csv}')\n\
                 ap.add_argument('--res', type=int, default={res})\n\
                 ap.add_argument('--ssaa', type=int, default={ssaa})\n\
                 ap.add_argument('--bake-ao', action='store_true')\n\
                 ap.add_argument('--out-dir', default='/content/work/{COLAB_PROJECT_NAME}/out')\n\
                 args = ap.parse_args()\n\
                 out_dir = Path(args.out_dir)\n\
                 out_dir.mkdir(parents=True, exist_ok=True)\n\
                 cmd = [\n\
                     'three2asset', 'gold-suite',\n\
                     '--out-dir', str(out_dir),\n\
                     '--res', str(args.res),\n\
                     '--ssaa', str(args.ssaa),\n\
                     '--fixtures', args.fixtures,\n\
                 ]\n\
                 if args.bake_ao:\n\
                     cmd.append('--bake-ao')\n\
                 proc = subprocess.run(cmd, check=False)\n\
                 summary = {{'project': '{COLAB_PROJECT_NAME}', 'exitCode': proc.returncode, 'outDir': str(out_dir)}}\n\
                 (out_dir / 'colab-batch-summary.json').write_text(json.dumps(summary, indent=2), encoding='utf-8')\n\
                 return proc.returncode\n\
             \n\
             if __name__ == '__main__':\n\
                 raise SystemExit(main())\n"
        );

        Ok(ColabBatchScriptOutput {
            gpu: gpu_flag.to_string(),
            tier,
            timeout_sec,
            fixtures,
            command,
            powershell_script,
            python_script,
            outbox_path: COLAB_SHARED_OUTBOX.to_string(),
            estimated_cu_per_hour: cu_hr,
        })
    }

    pub fn write_batch_bundle(
        &self,
        out_dir: &Path,
        req: &ColabBatchScriptRequest,
    ) -> T2aResult<(ColabBatchScriptOutput, PathBuf, PathBuf)> {
        let output = self.generate_batch_script(req)?;
        fs::create_dir_all(out_dir)?;
        let ps1 = out_dir.join("run_colab_batch.ps1");
        let py = out_dir.join("colab_batch_job.py");
        fs::write(&ps1, &output.powershell_script)?;
        fs::write(&py, &output.python_script)?;
        Ok((output, ps1, py))
    }
}

#[async_trait]
impl ComputeOffload for ColabOffloadAdapter {
    async fn is_available(&self, tier: ComputeTier) -> T2aResult<bool> {
        if tier_to_gpu_flag(tier).is_err() {
            return Ok(false);
        }
        Ok(discover_colab_safe_run(self.runner_path.as_deref()).is_some())
    }

    async fn execute(&self, request: ComputeOffloadRequest) -> T2aResult<ComputeOffloadResult> {
        let (gpu_flag, cu_hr) = tier_to_gpu_flag(request.tier)?;
        reject_forbidden_colab_args(&request.args)?;
        let timeout_sec = request.timeout_sec.clamp(60, COLAB_MAX_TIMEOUT_SEC);
        let runner = discover_colab_safe_run(self.runner_path.as_deref()).ok_or_else(|| {
            T2aError::NotFound(
                "colab-safe-run binary not found in PATH or T2A_COLAB_SAFE_RUN".to_string(),
            )
        })?;
        let started = Instant::now();
        let script_path = request.script_path.clone();
        let args = request.args.clone();
        let out = tokio::task::spawn_blocking(move || {
            let mut cmd = if runner
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("ps1"))
            {
                let mut c = Command::new("powershell");
                c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                    .arg(&runner);
                c
            } else {
                Command::new(&runner)
            };
            cmd.env("COLAB_PROJECT", COLAB_PROJECT_NAME)
                .arg("-Gpu")
                .arg(gpu_flag)
                .arg("-Timeout")
                .arg(timeout_sec.to_string())
                .arg(&script_path)
                .args(&args)
                .output()
        })
        .await
        .map_err(|err| T2aError::Storage(format!("colab offload join failed: {err}")))??;

        let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
        let est_cu = (duration_ms / 3_600_000.0) * cu_hr;
        Ok(ComputeOffloadResult {
            tier: request.tier,
            exit_code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
            output_paths: vec![COLAB_SHARED_OUTBOX.to_string()],
            estimated_compute_units: est_cu,
            duration_ms,
        })
    }
}
