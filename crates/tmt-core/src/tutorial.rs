// SPDX-License-Identifier: GPL-3.0-only
//! Five guided lessons that exercise the ordinary match state machine.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::puzzles::{PuzzleError, PuzzlePosition};
use crate::state::{MatchError, MatchEvent, MatchPhase, MatchState, MoveAction};
use crate::types::CardType;

pub const TUTORIAL_SCHEMA_VERSION: u8 = 1;
pub const TUTORIAL_LESSON_COUNT: usize = 5;
const DEFAULT_TUTORIALS: &str = include_str!("../../../assets/data/tutorials.v1.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TutorialLesson {
    ArrowCapture,
    BattleAndHex,
    AttackTypes,
    TargetOrder,
    ComboAndBacklash,
}

impl TutorialLesson {
    pub const ALL: [Self; TUTORIAL_LESSON_COUNT] = [
        Self::ArrowCapture,
        Self::BattleAndHex,
        Self::AttackTypes,
        Self::TargetOrder,
        Self::ComboAndBacklash,
    ];

    pub const fn number(self) -> u8 {
        self as u8 + 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TutorialInstruction {
    CaptureWithoutBattle,
    ReadBattleStats,
    UseType(CardType),
    PlaceForMultipleTargets,
    SelectComboTarget,
    FlipViaCombo,
    ObserveBacklash,
    AvoidBacklash,
}

impl TutorialInstruction {
    pub const fn hint(self) -> &'static str {
        match self {
            Self::CaptureWithoutBattle => {
                "Point an arrow at the unguarded side of the opposing card."
            }
            Self::ReadBattleStats => {
                "Face two opposing arrows. The displayed hexadecimal digits represent the high four bits of each combat stat."
            }
            Self::UseType(CardType::P) => "Use P to attack physical defense.",
            Self::UseType(CardType::M) => "Use M to attack magical defense.",
            Self::UseType(CardType::X) => "Use X to attack the lower of the two defenses.",
            Self::UseType(CardType::A) => {
                "Use A to compare the highest attacking stat against the defender's lowest stat."
            }
            Self::PlaceForMultipleTargets => {
                "Place a card pointing at both opposing guarded sides."
            }
            Self::SelectComboTarget => {
                "Choose the target with an arrow pointing at the other opposing card."
            }
            Self::FlipViaCombo => {
                "Battle the opponent whose arrows point to another opposing card."
            }
            Self::ObserveBacklash => {
                "Try the weak attack pointing back at your own card and observe the defender's combo."
            }
            Self::AvoidBacklash => {
                "Choose the card without an arrow toward the guarded enemy, avoiding a reversal of your adjacent card."
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TutorialCatalog {
    pub schema_version: u8,
    pub lessons: Vec<TutorialLessonDef>,
}

impl TutorialCatalog {
    pub fn from_json(json: &str) -> Result<Self, TutorialError> {
        let catalog: Self = serde_json::from_str(json)?;
        if catalog.schema_version != TUTORIAL_SCHEMA_VERSION {
            return Err(TutorialError::Version(catalog.schema_version));
        }
        let mut seen = [false; TUTORIAL_LESSON_COUNT];
        for lesson in &catalog.lessons {
            let index = usize::from(lesson.id.number() - 1);
            if std::mem::replace(&mut seen[index], true) {
                return Err(TutorialError::DuplicateLesson(lesson.id));
            }
        }
        for lesson in TutorialLesson::ALL {
            if !seen[usize::from(lesson.number() - 1)] {
                return Err(TutorialError::MissingLesson(lesson));
            }
        }
        Ok(catalog)
    }

    pub fn get(&self, lesson: TutorialLesson) -> Option<&TutorialLessonDef> {
        self.lessons.iter().find(|entry| entry.id == lesson)
    }

    pub fn session(&self, lesson: TutorialLesson) -> Result<TutorialSession, TutorialError> {
        if self.schema_version != TUTORIAL_SCHEMA_VERSION {
            return Err(TutorialError::Version(self.schema_version));
        }
        TutorialSession::from_lesson(
            self.get(lesson)
                .ok_or(TutorialError::MissingLesson(lesson))?,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TutorialLessonDef {
    pub id: TutorialLesson,
    pub name_key: String,
    pub description_key: String,
    pub steps: Vec<TutorialExerciseDef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TutorialExerciseDef {
    pub id: String,
    pub prompt_key: String,
    pub position: PuzzlePosition,
    /// Ordered actions of this exercise, including any subsequent target selection.
    pub allowed_actions: Vec<TutorialAllowedAction>,
    pub illegal_action_key: String,
    pub success_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TutorialAllowedAction {
    pub instruction: TutorialInstruction,
    pub action: MoveAction,
    pub feedback_key: String,
}

#[derive(Debug, Error)]
pub enum TutorialError {
    #[error("unsupported tutorial schema version {0}")]
    Version(u8),
    #[error("duplicate tutorial lesson {0:?}")]
    DuplicateLesson(TutorialLesson),
    #[error("missing tutorial lesson {0:?}")]
    MissingLesson(TutorialLesson),
    #[error("tutorial lesson {0:?} contains no exercises")]
    EmptyLesson(TutorialLesson),
    #[error("invalid or duplicate tutorial exercise {0}")]
    InvalidExercise(String),
    #[error("tutorial exercise {exercise} has an invalid position: {source}")]
    InvalidPosition {
        exercise: String,
        #[source]
        source: PuzzleError,
    },
    #[error("tutorial exercise {exercise} has an invalid action at index {index}: {source}")]
    InvalidAction {
        exercise: String,
        index: usize,
        #[source]
        source: MatchError,
    },
    #[error("tutorial exercise {0} ends with an unresolved battle target")]
    UnresolvedTargets(String),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoachingFeedback {
    Correct,
    ExerciseComplete,
    LessonComplete,
    IllegalAction,
    TryAgain(TutorialInstruction),
    AdvanceExercise,
    AlreadyComplete,
}

impl CoachingFeedback {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Correct => "Correct. Continue to the next instruction.",
            Self::ExerciseComplete => "Exercise complete.",
            Self::LessonComplete => "Lesson complete.",
            Self::IllegalAction => "Choose an available hand card, empty square or pending target.",
            Self::TryAgain(instruction) => instruction.hint(),
            Self::AdvanceExercise => "Advance to the next exercise.",
            Self::AlreadyComplete => "This lesson is complete.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TutorialStatus {
    Practicing,
    ExerciseComplete,
    LessonComplete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TutorialStepResult {
    pub feedback: CoachingFeedback,
    pub events: Vec<MatchEvent>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorialProgress {
    completed: [bool; TUTORIAL_LESSON_COUNT],
}

impl TutorialProgress {
    pub fn is_complete(&self, lesson: TutorialLesson) -> bool {
        self.completed[usize::from(lesson.number() - 1)]
    }

    pub fn complete(&mut self, session: &TutorialSession) -> bool {
        if session.status != TutorialStatus::LessonComplete {
            return false;
        }
        self.completed[usize::from(session.lesson().number() - 1)] = true;
        true
    }

    pub fn next_lesson(&self) -> Option<TutorialLesson> {
        TutorialLesson::ALL
            .into_iter()
            .find(|&lesson| !self.is_complete(lesson))
    }
}

#[derive(Clone, Debug)]
pub struct TutorialSession {
    definition: TutorialLessonDef,
    initial_states: Vec<MatchState>,
    exercise_index: usize,
    step_index: usize,
    state: MatchState,
    status: TutorialStatus,
}

impl TutorialSession {
    pub fn new(lesson: TutorialLesson) -> Self {
        TutorialCatalog::from_json(DEFAULT_TUTORIALS)
            .expect("embedded tutorial catalog")
            .session(lesson)
            .expect("embedded tutorial lesson")
    }

    pub fn from_lesson(lesson: &TutorialLessonDef) -> Result<Self, TutorialError> {
        if lesson.steps.is_empty() {
            return Err(TutorialError::EmptyLesson(lesson.id));
        }
        let mut ids = BTreeSet::new();
        let mut initial_states = Vec::with_capacity(lesson.steps.len());
        for exercise in &lesson.steps {
            if exercise.id.is_empty()
                || !ids.insert(&exercise.id)
                || exercise.allowed_actions.is_empty()
            {
                return Err(TutorialError::InvalidExercise(exercise.id.clone()));
            }
            let initial =
                exercise
                    .position
                    .start()
                    .map_err(|source| TutorialError::InvalidPosition {
                        exercise: exercise.id.clone(),
                        source,
                    })?;
            let mut state = initial.clone();
            for (index, allowed) in exercise.allowed_actions.iter().enumerate() {
                state.apply_action(allowed.action).map_err(|source| {
                    TutorialError::InvalidAction {
                        exercise: exercise.id.clone(),
                        index,
                        source,
                    }
                })?;
            }
            if matches!(state.phase(), MatchPhase::SelectBattleTarget { .. }) {
                return Err(TutorialError::UnresolvedTargets(exercise.id.clone()));
            }
            initial_states.push(initial);
        }
        let state = initial_states[0].clone();
        Ok(Self {
            definition: lesson.clone(),
            initial_states,
            exercise_index: 0,
            step_index: 0,
            state,
            status: TutorialStatus::Practicing,
        })
    }

    pub const fn lesson(&self) -> TutorialLesson {
        self.definition.id
    }

    pub fn definition(&self) -> &TutorialLessonDef {
        &self.definition
    }

    pub fn current_exercise(&self) -> &TutorialExerciseDef {
        &self.definition.steps[self.exercise_index]
    }

    pub fn current_allowed_action(&self) -> Option<&TutorialAllowedAction> {
        (self.status == TutorialStatus::Practicing)
            .then(|| &self.current_exercise().allowed_actions[self.step_index])
    }

    pub const fn status(&self) -> TutorialStatus {
        self.status
    }

    pub fn state(&self) -> &MatchState {
        &self.state
    }

    pub fn instruction(&self) -> Option<TutorialInstruction> {
        self.current_allowed_action()
            .map(|allowed| allowed.instruction)
    }

    pub fn expected_action(&self) -> Option<MoveAction> {
        self.current_allowed_action().map(|allowed| allowed.action)
    }

    pub fn exercise_number(&self) -> (usize, usize) {
        (self.exercise_index + 1, self.definition.steps.len())
    }

    pub fn apply_action(&mut self, action: MoveAction) -> TutorialStepResult {
        let feedback = match self.status {
            TutorialStatus::ExerciseComplete => CoachingFeedback::AdvanceExercise,
            TutorialStatus::LessonComplete => CoachingFeedback::AlreadyComplete,
            TutorialStatus::Practicing => {
                if !self.state.legal_moves().contains(&action) {
                    CoachingFeedback::IllegalAction
                } else if Some(action) != self.expected_action() {
                    CoachingFeedback::TryAgain(self.instruction().expect("active instruction"))
                } else {
                    let events = self
                        .state
                        .apply_action(action)
                        .expect("valid tutorial action");
                    self.step_index += 1;
                    let feedback =
                        if self.step_index == self.current_exercise().allowed_actions.len() {
                            if self.exercise_index + 1 == self.definition.steps.len() {
                                self.status = TutorialStatus::LessonComplete;
                                CoachingFeedback::LessonComplete
                            } else {
                                self.status = TutorialStatus::ExerciseComplete;
                                CoachingFeedback::ExerciseComplete
                            }
                        } else {
                            CoachingFeedback::Correct
                        };
                    return TutorialStepResult { feedback, events };
                }
            }
        };
        TutorialStepResult {
            feedback,
            events: Vec::new(),
        }
    }

    pub fn advance_exercise(&mut self) -> bool {
        if self.status != TutorialStatus::ExerciseComplete {
            return false;
        }
        self.exercise_index += 1;
        self.step_index = 0;
        self.state = self.initial_states[self.exercise_index].clone();
        self.status = TutorialStatus::Practicing;
        true
    }
}
