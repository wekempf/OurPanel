//! The TOML provider owns refresh policy: one immutable snapshot per startup.
use std::{env, fmt, fs, io::ErrorKind, path::Path};

use open_feature::{
    EvaluationContext, EvaluationError, EvaluationErrorCode, EvaluationResult, OpenFeature,
    StructValue, async_trait,
    provider::{FeatureProvider, ProviderMetadata, ResolutionDetails},
};

use crate::application::release::{
    APPLICATION_SHELL, ApplicationShell, CalendarDecorations, DECORATIONS, HouseholdTasks, Release,
    ReleaseDecisions, TASKS, WEATHER, Weather,
};

pub const PROVIDER: &str = "toml";
const FILE: &str = "toggles.toml";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    ImplicitDefaults,
    File,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    Executable(ErrorKind),
    Read(ErrorKind),
    NotFile,
    InvalidToml,
    UnknownSection,
    InvalidSection,
    UnknownToggle,
    ExpectedBoolean,
    Evaluation,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Executable(kind) => write!(f, "cannot locate executable ({kind})"),
            Self::Read(kind) => write!(f, "cannot read {FILE} ({kind})"),
            Self::NotFile => write!(f, "{FILE} must be a regular file"),
            Self::InvalidToml => write!(f, "malformed {FILE}"),
            Self::UnknownSection => write!(f, "only [release] is allowed in {FILE}"),
            Self::InvalidSection => write!(f, "expected a [release] table in {FILE}"),
            Self::UnknownToggle => write!(f, "unknown release toggle in {FILE}"),
            Self::ExpectedBoolean => write!(f, "release toggles in {FILE} must be booleans"),
            Self::Evaluation => write!(f, "OpenFeature could not resolve {APPLICATION_SHELL}"),
        }
    }
}

impl std::error::Error for LoadError {}

pub async fn load() -> Result<(Source, ReleaseDecisions), LoadError> {
    let executable = env::current_exe().map_err(|error| LoadError::Executable(error.kind()))?;
    load_file(&executable.with_file_name(FILE)).await
}

async fn load_file(path: &Path) -> Result<(Source, ReleaseDecisions), LoadError> {
    // A dangling symlink is a broken deployment, not permission to enable every gate.
    let contents = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(LoadError::Read(error.kind())),
        Ok(_) => {
            let metadata = fs::metadata(path).map_err(|error| LoadError::Read(error.kind()))?;
            if !metadata.is_file() {
                return Err(LoadError::NotFile);
            }
            Some(fs::read_to_string(path).map_err(|error| LoadError::Read(error.kind()))?)
        }
    };
    resolve(contents.as_deref()).await
}

async fn resolve(contents: Option<&str>) -> Result<(Source, ReleaseDecisions), LoadError> {
    let (source, (application_shell, weather, tasks, decorations)) = match contents {
        None => (Source::ImplicitDefaults, (true, true, true, false)),
        Some(text) => (Source::File, parse_flags(text)?),
    };
    let provider = TomlProvider {
        metadata: ProviderMetadata::new(PROVIDER),
        application_shell,
        weather,
        tasks,
        decorations,
    };
    Ok((source, evaluate(provider).await?))
}

async fn evaluate(provider: impl FeatureProvider) -> Result<ReleaseDecisions, LoadError> {
    let mut api = OpenFeature::default();
    api.set_provider(provider).await;
    let enabled = api
        .create_client()
        .get_bool_value(APPLICATION_SHELL, None, None)
        .await
        .map_err(|_| LoadError::Evaluation)?;
    let weather = api
        .create_client()
        .get_bool_value(WEATHER, None, None)
        .await
        .map_err(|_| LoadError::Evaluation)?;
    let tasks = api
        .create_client()
        .get_bool_value(TASKS, None, None)
        .await
        .map_err(|_| LoadError::Evaluation)?;
    let decorations = api
        .create_client()
        .get_bool_value(DECORATIONS, None, None)
        .await
        .map_err(|_| LoadError::Evaluation)?;
    Ok(ReleaseDecisions {
        decorations: Release::resolve(enabled && decorations, CalendarDecorations),
        tasks: Release::resolve(enabled && tasks, HouseholdTasks),
        application_shell: Release::resolve(enabled, ApplicationShell),
        weather: Release::resolve(enabled && weather, Weather),
    })
}

fn parse_flags(text: &str) -> Result<(bool, bool, bool, bool), LoadError> {
    let document = text
        .parse::<toml::Table>()
        .map_err(|_| LoadError::InvalidToml)?;
    if document.keys().any(|key| key != "release") {
        return Err(LoadError::UnknownSection);
    }
    let Some(section) = document.get("release") else {
        return Ok((false, false, false, false));
    };
    let flags = section.as_table().ok_or(LoadError::InvalidSection)?;
    if flags
        .keys()
        .any(|key| key != APPLICATION_SHELL && key != WEATHER && key != TASKS && key != DECORATIONS)
    {
        return Err(LoadError::UnknownToggle);
    }
    let flag = |key: &str| {
        flags.get(key).map_or(Ok(false), |value| {
            value.as_bool().ok_or(LoadError::ExpectedBoolean)
        })
    };
    Ok((
        flag(APPLICATION_SHELL)?,
        flag(WEATHER)?,
        flag(TASKS)?,
        flag(DECORATIONS)?,
    ))
}

struct TomlProvider {
    metadata: ProviderMetadata,
    application_shell: bool,
    weather: bool,
    tasks: bool,
    decorations: bool,
}

fn unsupported<T>(key: &str) -> EvaluationResult<ResolutionDetails<T>> {
    let code = if key == APPLICATION_SHELL || key == WEATHER || key == TASKS || key == DECORATIONS {
        EvaluationErrorCode::TypeMismatch
    } else {
        EvaluationErrorCode::FlagNotFound
    };
    Err(EvaluationError {
        code,
        message: None,
    })
}

#[async_trait]
impl FeatureProvider for TomlProvider {
    fn metadata(&self) -> &ProviderMetadata {
        &self.metadata
    }

    async fn resolve_bool_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<bool>> {
        match key {
            APPLICATION_SHELL => Ok(ResolutionDetails::new(self.application_shell)),
            WEATHER => Ok(ResolutionDetails::new(self.weather)),
            TASKS => Ok(ResolutionDetails::new(self.tasks)),
            DECORATIONS => Ok(ResolutionDetails::new(self.decorations)),
            _ => unsupported(key),
        }
    }

    async fn resolve_int_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<i64>> {
        unsupported(key)
    }

    async fn resolve_float_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<f64>> {
        unsupported(key)
    }

    async fn resolve_string_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<String>> {
        unsupported(key)
    }

    async fn resolve_struct_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<StructValue>> {
        unsupported(key)
    }
}

#[cfg(test)]
mod tests;
