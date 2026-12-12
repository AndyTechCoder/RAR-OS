//! Closed public Android method descriptors. No method-name-only dispatch,
//! user framework override, class lookup on a host or reflective fallback.
#![forbid(unsafe_code)]
use super::super::{
    Error, Result,
    dex::{File, instruction::Kind},
};

pub const CLASS: &str = "Ljava/lang/Class;";
pub const INTENT: &str = "Landroid/content/Intent;";
pub const ACT: &str = "Landroid/app/Activity;";
pub const CLICK: &str = "Landroid/view/View$OnClickListener;";
pub const STRING: &str = "Ljava/lang/String;";
pub const VIEW: &str = "Landroid/view/View;";
pub const TEXT: &str = "Landroid/widget/TextView;";
pub const BUTTON: &str = "Landroid/widget/Button;";
pub const EDIT: &str = "Landroid/widget/EditText;";
pub const COLUMN: &str = "Landroid/widget/LinearLayout;";
pub const METER: &str = "Landroid/widget/ProgressBar;";
pub const PREF: &str = "Landroid/content/SharedPreferences;";
pub const EDITOR: &str = "Landroid/content/SharedPreferences$Editor;";
pub const LOCATOR: &str = "Landroid/location/LocationManager;";
pub const FIX: &str = "Landroid/location/Location;";
pub const NOTIFY: &str = "Landroid/app/NotificationManager;";
pub const NOTICE: &str = "Landroid/app/Notification;";
pub const CHANNEL: &str = "Landroid/app/NotificationChannel;";
pub const BUILDER: &str = "Landroid/app/Notification$Builder;";
pub const OBJECT: &str = "Ljava/lang/Object;";
pub const BUNDLE: &str = "Landroid/os/Bundle;";

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum Life {
    Create,
    Start,
    Resume,
    Pause,
    Stop,
    Destroy,
    Restart,
    Back,
    Result,
    Permissions,
}
impl Life {
    pub const ALL: [Self; 10] = [
        Self::Create,
        Self::Start,
        Self::Resume,
        Self::Pause,
        Self::Stop,
        Self::Destroy,
        Self::Restart,
        Self::Back,
        Self::Result,
        Self::Permissions,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Create => "onCreate",
            Self::Start => "onStart",
            Self::Resume => "onResume",
            Self::Pause => "onPause",
            Self::Stop => "onStop",
            Self::Destroy => "onDestroy",
            Self::Restart => "onRestart",
            Self::Back => "onBackPressed",
            Self::Result => "onActivityResult",
            Self::Permissions => "onRequestPermissionsResult",
        }
    }
    pub fn descriptor(self) -> &'static str {
        if self == Self::Create {
            "(Landroid/os/Bundle;)V"
        } else if self == Self::Result {
            "(IILandroid/content/Intent;)V"
        } else if self == Self::Permissions {
            "(I[Ljava/lang/String;[I)V"
        } else {
            "()V"
        }
    }
    pub fn resolve(name: &str, sig: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|&x| name == x.name() && sig == x.descriptor())
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum Api {
    Base,
    Life(Life),
    Finish,
    Intent,
    LocalIntent,
    ActionIntent,
    Action,
    Mime,
    Chooser,
    Send,
    PutExtra,
    GetExtra,
    GetIntent,
    Open,
    SetResult,
    Content,
    Inflate,
    FindView,
    ResourceText,
    ResourceString,
    Preferences,
    Permission,
    Request,
    StringEquals,
    Concat,
    Radius,
    Service,
    CreateView,
    HorizontalProgress,
    Orientation,
    Append,
    SetText,
    GetText,
    Hint,
    TextSize,
    Listener,
    Enable,
    Enabled,
    Visible,
    Visibility,
    SetId,
    GetId,
    SetMax,
    SetProgress,
    IntString,
    StringLength,
    AsString,
    Library,
    IntValue,
    StringValue,
    Edit,
    PutInt,
    PutString,
    Commit,
    LastLocation,
    Accuracy,
    Provider,
    CreateChannel,
    RegisterChannel,
    CreateBuilder,
    Icon,
    Title,
    Body,
    Build,
    Publish,
}
impl Api {
    pub fn kind(self) -> Kind {
        match self {
            Self::Base
            | Self::Intent
            | Self::LocalIntent
            | Self::ActionIntent
            | Self::CreateView
            | Self::HorizontalProgress
            | Self::CreateChannel
            | Self::CreateBuilder => Kind::Direct,
            Self::Life(_) => Kind::Super,
            Self::IntString | Self::Library | Self::Chooser => Kind::Static,
            Self::Edit
            | Self::IntValue
            | Self::StringValue
            | Self::PutInt
            | Self::PutString
            | Self::Commit => Kind::Interface,
            _ => Kind::Virtual,
        }
    }
    pub fn resolve(file: &File<'_>, id: u16) -> Result<Self> {
        let method = file.method(id)?;
        let owner = file.ty(method.owner)?;
        let name = file.name(id)?;
        let descriptor = file.signature(id)?;
        let sig = descriptor.as_str();
        let owner = if file.inherited_activity(id)? {
            ACT
        } else {
            owner
        };
        if owner == ACT {
            if let Some(event) = Life::resolve(name, sig) {
                return Ok(Self::Life(event));
            }
        }
        Ok(match (owner, name, sig) {
            (ACT, "<init>", "()V") => Self::Base,
            (ACT, "finish", "()V") => Self::Finish,
            (ACT, "startActivityForResult", "(Landroid/content/Intent;I)V") => Self::Open,
            (ACT, "setResult", "(ILandroid/content/Intent;)V") => Self::SetResult,
            (ACT, "getIntent", "()Landroid/content/Intent;") => Self::GetIntent,
            (ACT | "Landroid/content/Context;", "startActivity", "(Landroid/content/Intent;)V") => {
                Self::Send
            }
            (INTENT, "<init>", "()V") => Self::Intent,
            (INTENT, "<init>", "(Ljava/lang/String;)V") => Self::ActionIntent,
            (INTENT, "setAction", "(Ljava/lang/String;)Landroid/content/Intent;") => Self::Action,
            (INTENT, "setType", "(Ljava/lang/String;)Landroid/content/Intent;") => Self::Mime,
            (
                INTENT,
                "createChooser",
                "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
            ) => Self::Chooser,
            (INTENT, "<init>", "(Landroid/content/Context;Ljava/lang/Class;)V") => {
                Self::LocalIntent
            }
            (
                INTENT,
                "putExtra",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;"
                | "(Ljava/lang/String;Ljava/lang/CharSequence;)Landroid/content/Intent;",
            ) => Self::PutExtra,
            (INTENT, "getStringExtra", "(Ljava/lang/String;)Ljava/lang/String;") => Self::GetExtra,
            (ACT, "setContentView", "(Landroid/view/View;)V") => Self::Content,
            (ACT, "setContentView", "(I)V") => Self::Inflate,
            (ACT, "findViewById", "(I)Landroid/view/View;") => Self::FindView,
            (ACT | "Landroid/content/Context;", "getString", "(I)Ljava/lang/String;") => {
                Self::ResourceString
            }
            (TEXT | BUTTON | EDIT, "setText", "(I)V") => Self::ResourceText,
            (ACT, "getPreferences", "(I)Landroid/content/SharedPreferences;") => Self::Preferences,
            (ACT | "Landroid/content/Context;", "checkSelfPermission", "(Ljava/lang/String;)I") => {
                Self::Permission
            }
            (ACT, "requestPermissions", "([Ljava/lang/String;I)V") => Self::Request,
            (STRING, "equals", "(Ljava/lang/Object;)Z") => Self::StringEquals,
            (STRING, "concat", "(Ljava/lang/String;)Ljava/lang/String;") => Self::Concat,
            (FIX, "getAccuracy", "()F") => Self::Radius,
            (ACT, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;") => Self::Service,
            (TEXT | BUTTON | EDIT | COLUMN, "<init>", "(Landroid/content/Context;)V") => {
                Self::CreateView
            }
            (METER, "<init>", "(Landroid/content/Context;Landroid/util/AttributeSet;I)V") => {
                Self::HorizontalProgress
            }
            (COLUMN, "setOrientation", "(I)V") => Self::Orientation,
            (COLUMN, "addView", "(Landroid/view/View;)V") => Self::Append,
            (TEXT | BUTTON | EDIT, "setText", "(Ljava/lang/CharSequence;)V") => Self::SetText,
            (TEXT | BUTTON | EDIT, "getText", "()Ljava/lang/CharSequence;") => Self::GetText,
            (EDIT, "getText", "()Landroid/text/Editable;") => Self::GetText,
            (TEXT | BUTTON | EDIT, "setHint", "(Ljava/lang/CharSequence;)V") => Self::Hint,
            (TEXT | BUTTON | EDIT, "setTextSize", "(F)V") => Self::TextSize,
            (
                VIEW | TEXT | BUTTON | EDIT | COLUMN | METER,
                "setOnClickListener",
                "(Landroid/view/View$OnClickListener;)V",
            ) => Self::Listener,
            (VIEW | TEXT | BUTTON | EDIT | COLUMN | METER, "setEnabled", "(Z)V") => Self::Enable,
            (VIEW | TEXT | BUTTON | EDIT | COLUMN | METER, "isEnabled", "()Z") => Self::Enabled,
            (VIEW | TEXT | BUTTON | EDIT | COLUMN | METER, "setVisibility", "(I)V") => {
                Self::Visible
            }
            (VIEW | TEXT | BUTTON | EDIT | COLUMN | METER, "getVisibility", "()I") => {
                Self::Visibility
            }
            (VIEW | TEXT | BUTTON | EDIT | COLUMN | METER, "setId", "(I)V") => Self::SetId,
            (VIEW | TEXT | BUTTON | EDIT | COLUMN | METER, "getId", "()I") => Self::GetId,
            (METER, "setMax", "(I)V") => Self::SetMax,
            (METER, "setProgress", "(I)V") => Self::SetProgress,
            ("Ljava/lang/Integer;", "toString", "(I)Ljava/lang/String;") => Self::IntString,
            (STRING, "valueOf", "(I)Ljava/lang/String;") => Self::IntString,
            (STRING, "length", "()I") => Self::StringLength,
            (OBJECT | STRING, "toString", "()Ljava/lang/String;") => Self::AsString,
            ("Ljava/lang/System;", "loadLibrary", "(Ljava/lang/String;)V") => Self::Library,
            (PREF, "getInt", "(Ljava/lang/String;I)I") => Self::IntValue,
            (PREF, "getString", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;") => {
                Self::StringValue
            }
            (PREF, "edit", "()Landroid/content/SharedPreferences$Editor;") => Self::Edit,
            (
                EDITOR,
                "putInt",
                "(Ljava/lang/String;I)Landroid/content/SharedPreferences$Editor;",
            ) => Self::PutInt,
            (
                EDITOR,
                "putString",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/SharedPreferences$Editor;",
            ) => Self::PutString,
            (EDITOR, "commit", "()Z") => Self::Commit,
            (
                LOCATOR,
                "getLastKnownLocation",
                "(Ljava/lang/String;)Landroid/location/Location;",
            ) => Self::LastLocation,
            (FIX, "hasAccuracy", "()Z") => Self::Accuracy,
            (FIX, "getProvider", "()Ljava/lang/String;") => Self::Provider,
            (CHANNEL, "<init>", "(Ljava/lang/String;Ljava/lang/CharSequence;I)V") => {
                Self::CreateChannel
            }
            (NOTIFY, "createNotificationChannel", "(Landroid/app/NotificationChannel;)V") => {
                Self::RegisterChannel
            }
            (BUILDER, "<init>", "(Landroid/content/Context;Ljava/lang/String;)V") => {
                Self::CreateBuilder
            }
            (BUILDER, "setSmallIcon", "(I)Landroid/app/Notification$Builder;") => Self::Icon,
            (
                BUILDER,
                "setContentTitle",
                "(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;",
            ) => Self::Title,
            (
                BUILDER,
                "setContentText",
                "(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;",
            ) => Self::Body,
            (BUILDER, "build", "()Landroid/app/Notification;") => Self::Build,
            (NOTIFY, "notify", "(ILandroid/app/Notification;)V") => Self::Publish,
            _ => return Err(Error::Unsupported),
        })
    }
}
pub fn allocatable(ty: &str) -> bool {
    matches!(
        ty,
        TEXT | BUTTON | EDIT | COLUMN | METER | BUILDER | CHANNEL | INTENT
    )
}
pub fn known(ty: &str) -> bool {
    allocatable(ty)
        || matches!(
            ty,
            CLASS
                | ACT
                | CLICK
                | STRING
                | VIEW
                | PREF
                | EDITOR
                | LOCATOR
                | FIX
                | NOTIFY
                | NOTICE
                | OBJECT
                | super::super::dex::STRINGS_TYPE
                | super::super::dex::INTS_TYPE
                | BUNDLE
                | "Ljava/lang/Integer;"
                | "Ljava/lang/System;"
                | "Ljava/lang/CharSequence;"
                | "Landroid/content/Context;"
                | "Landroid/util/AttributeSet;"
                | "Landroid/text/Editable;"
                | "I"
                | "F"
                | "S"
                | "B"
                | "C"
                | "Z"
                | "V"
        )
}
