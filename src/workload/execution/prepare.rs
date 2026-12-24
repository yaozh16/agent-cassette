//! Convert dataset actions into AgentENV shell commands.
use super::super::{
    dataset::TraceStep,
    prewarm::{PreparedStep, StepPreparer},
    storage::Result,
};
use bytes::Bytes;
use serde_json::json;

pub(crate) struct EncodedCommand(pub Bytes);

pub(crate) struct CommandPreparer<'a> {
    pub setup: Option<&'a str>,
    pub delay_scale: f64,
}

impl StepPreparer<TraceStep> for CommandPreparer<'_> {
    type Payload = EncodedCommand;

    fn prepare(&self, step: TraceStep) -> Result<PreparedStep<EncodedCommand>> {
        let cmd = step.command(self.setup);
        let mut frame = Vec::with_capacity(cmd.len() + 96);
        frame.resize(5, 0);
        serde_json::to_writer(
            &mut frame,
            &json!({"process":{"cmd":"/bin/bash","args":["-l","-c",cmd]},"stdin":false}),
        )?;
        let len = (frame.len() - 5) as u32;
        frame[1..5].copy_from_slice(&len.to_be_bytes());
        Ok(PreparedStep {
            delay_sec: step.delay_sec * self.delay_scale,
            payload: EncodedCommand(frame.into()),
        })
    }
}

impl TraceStep {
    // Match the SWE editor's treatment of presentation newlines in tool arguments.
    fn editor(&self) -> Option<String> {
        let mut args = shlex::split(&self.action)?;
        if args.get(1)? != "str_replace" {
            return None;
        }
        for flag in ["--old_str", "--new_str"] {
            let index = args.iter().position(|v| v == flag)? + 1;
            let arg = args.get_mut(index)?;
            let value = arg
                .strip_prefix("\r\n")
                .or_else(|| arg.strip_prefix('\n'))
                .unwrap_or(arg);
            let value = value
                .strip_suffix("\r\n")
                .or_else(|| value.strip_suffix('\n'))
                .unwrap_or(value);
            if flag == "--old_str" && value.is_empty() {
                return None;
            }
            *arg = value.into();
        }
        shlex::try_join(args.iter().map(String::as_str)).ok()
    }

    fn command(&self, setup: Option<&str>) -> String {
        let edit = self
            .action
            .starts_with("str_replace_editor ")
            .then(|| self.editor())
            .flatten();
        let mut parts = vec![
            "set +o pipefail",
            "export PAGER=cat MANPAGER=cat GIT_PAGER=cat LESS=-FRX",
        ];
        parts.extend(setup.filter(|s| !s.is_empty()));
        parts.push(edit.as_deref().unwrap_or(&self.action));
        parts.join("; ")
    }
}
