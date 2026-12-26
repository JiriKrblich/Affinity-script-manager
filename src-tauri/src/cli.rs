//! Headless entry point. The desktop and terminal share one executable and profile.
mod launcher;
use crate::{community::download::TerminalCatalog, profiles};
use anyhow::{Context, Error, Result, bail, ensure};
use asm_affinity::Bridge;
use asm_core::{
    community::{Entry, updates::Plan},
    import::native::Batch,
    index::Index,
    ipc::CommandError,
    library::Library,
    metadata::{Script, stem},
};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal, Write},
    path::Path,
};

#[tauri::command]
pub fn install_cli() -> Result<String, CommandError> {
    launcher::install().map_err(CommandError::from)
}

#[derive(Parser)]
#[command(
    name = "asm",
    version,
    about = "Manage Script Manager for Affinity scripts"
)]
struct Args {
    #[arg(long, global = true, help = "Print a machine-readable result")]
    json: bool,
    #[arg(
        long,
        global = true,
        help = "Preview changes without writing, installing or running code"
    )]
    dry_run: bool,
    #[arg(
        long,
        short = 'y',
        global = true,
        help = "Confirm replacement or moving scripts to Trash"
    )]
    yes: bool,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Import a .js, .afscript or .afscripts file, or install a Community script
    Install {
        script: String,
        #[arg(long)]
        community: bool,
        #[arg(long, help = "Save only to the local library")]
        local: bool,
    },
    /// List local scripts
    List,
    /// Search configured Community sources
    Search { query: String },
    /// Update one script or all unambiguous Community matches
    Update {
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        script: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long, help = "Update only the local copy")]
        local: bool,
    },
    /// Move a local script to Trash. The Affinity copy is unchanged
    Uninstall { script: String },
    /// Run a trusted JavaScript file or local library script in Affinity
    Run { script: String },
    /// Check the Affinity connection
    Status,
}

pub fn main(identifier: &str) -> i32 {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        // The release executable uses the GUI subsystem. Reuse the invoking console.
        unsafe {
            AttachConsole(u32::MAX);
        }
    }
    let raw: Vec<_> = std::env::args_os().skip(2).collect();
    let args = match Args::try_parse_from(std::iter::once("asm".into()).chain(raw.iter().cloned()))
    {
        Ok(args) => args,
        Err(err) => {
            if err.use_stderr() && raw.iter().any(|a| a == "--json") {
                println!("{}", json!({"error":err.to_string()}));
            } else {
                let _ = err.print();
            }
            return err.exit_code();
        }
    };
    let result = tokio::runtime::Runtime::new()
        .map_err(Error::from)
        .and_then(|rt| rt.block_on(args.dispatch(identifier)));
    match result {
        Ok(rows) => {
            if args.json {
                println!("{}", json!({"dryRun":args.dry_run,"results":rows}));
            } else if rows.is_empty() {
                println!("No matches.");
            } else {
                for row in rows {
                    let prefix = if args.dry_run { "[dry run] " } else { "" };
                    let cells = row
                        .as_object()
                        .expect("CLI result row")
                        .iter()
                        .map(|(key, value)| {
                            let text = value
                                .as_str()
                                .map_or_else(|| value.to_string(), str::to_owned);
                            format!("{key}: {}", text.replace(char::is_control, " "))
                        })
                        .collect::<Vec<_>>();
                    println!("{prefix}{}", cells.join("  "));
                }
            }
            0
        }
        Err(e) => {
            if args.json {
                println!("{}", json!({"error":format!("{e:#}")}));
            } else {
                eprintln!("asm: {}", format!("{e:#}").replace(char::is_control, " "));
            }
            1
        }
    }
}

fn one<'a, T>(mut rows: impl Iterator<Item = &'a T>, name: &str) -> Result<&'a T> {
    let found = rows.next().with_context(|| format!("Not found: {name}"))?;
    ensure!(rows.next().is_none(), "Ambiguous script: {name}");
    Ok(found)
}
fn lookup<'a>(rows: &'a [Script], name: &str) -> Result<&'a Script> {
    if let Some(row) = rows.iter().find(|r| r.file == name) {
        return Ok(row);
    }
    let key = stem(name);
    one(
        rows.iter()
            .filter(|r| stem(&r.file) == key || stem(&r.info.name) == key),
        name,
    )
}

impl Args {
    fn confirm(&self, question: &str) -> Result<()> {
        if self.dry_run || self.yes {
            return Ok(());
        }
        ensure!(
            !self.json && io::stdin().is_terminal() && io::stderr().is_terminal(),
            "{question} Pass --yes to confirm."
        );
        eprint!("{} [y/N] ", question.replace(char::is_control, " "));
        io::stderr().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        ensure!(
            matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes"),
            "Cancelled"
        );
        Ok(())
    }

    async fn dispatch(&self, identifier: &str) -> Result<Vec<Value>> {
        let base = dirs::data_dir()
            .context("Missing data directory")?
            .join(identifier);
        let config = dirs::config_dir().context("Missing configuration directory")?;
        asm_core::legacy::register(profiles::SOURCES.iter().map(|s| config.join(s)).collect())?;
        let bridge = Bridge::default();
        if matches!(self.command, Cmd::Status) {
            let titles = bridge.titles().await.map_err(Error::msg)?;
            return Ok(vec![
                json!({"status":"Connected","visibleScripts":titles.len()}),
            ]);
        }
        let (root, path) = profiles::terminal(&base).map_err(Error::msg)?;
        if let Cmd::Search { query } = &self.command {
            return search(&root, query).await;
        }
        let library = if path.try_exists()? {
            Some(Library::existing(&path)?)
        } else {
            None
        };
        let files = match &library {
            Some(lib) => Index::default().local_listing(lib)?,
            None => vec![],
        };
        let lib = || library.as_ref().context("Empty library");
        let mut tasks = Vec::new();
        let mut catalog = None;
        let local = match &self.command {
            Cmd::List => {
                return Ok(files
                    .iter()
                    .map(|f| json!({"file":f.file,"name":f.info.name,"version":f.info.version}))
                    .collect());
            }
            Cmd::Uninstall { script } => {
                let item = lookup(&files, script)?;
                self.confirm(&format!("Move {} to Trash?", item.file))?;
                if !self.dry_run {
                    crate::local::trash_script(lib()?, item)?;
                }
                return Ok(vec![json!({"file":item.file,"action":"trash local copy"})]);
            }
            Cmd::Run { script } => {
                let input = Path::new(script);
                let code = if input.is_file() {
                    ensure!(
                        input
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("js")),
                        "Run expects a .js file"
                    );
                    let batch = Batch::read(vec![input.into()]).map_err(Error::msg)?;
                    batch.draft(0).context("Empty script")?.1.to_owned()
                } else {
                    ensure!(
                        input.components().count() == 1,
                        "Script path does not exist: {script}"
                    );
                    lib()?.read(&lookup(&files, script)?.file)?
                };
                ensure!(!code.trim().is_empty(), "Empty script");
                let output = if self.dry_run {
                    String::new()
                } else {
                    bridge.execute(&code).await.map_err(Error::msg)?
                };
                return Ok(vec![
                    json!({"action":"run","script":script,"output":output}),
                ]);
            }
            Cmd::Install {
                script,
                community: false,
                local,
            } => {
                let batch = Batch::read(vec![script.into()]).map_err(Error::msg)?;
                for (i, item) in batch.items().into_iter().enumerate() {
                    let code = batch.draft(i).context("Missing script")?.1;
                    tasks.push((item.file, Source::File(code.to_owned())));
                }
                *local
            }
            Cmd::Install {
                script,
                community: true,
                local,
            } => {
                let service = TerminalCatalog::load(&root).await.map_err(Error::msg)?;
                let key = stem(script);
                let entry = one(
                    service
                        .catalog
                        .entries
                        .iter()
                        .filter(|e| e.id == *script || stem(&e.name) == key),
                    script,
                )?;
                ensure!(entry.problem.is_none(), "Script unavailable");
                tasks.push((
                    format!("{}.js", stem(&entry.name)),
                    Source::Community(Box::new(entry.clone())),
                ));
                catalog = Some(service);
                *local
            }
            Cmd::Update { script, local, .. } => {
                let service = TerminalCatalog::load(&root).await.map_err(Error::msg)?;
                let plan = Plan::new(&files, &service.catalog);
                let updates = if let Some(name) = script {
                    vec![
                        plan.lookup(&lookup(&files, name)?.file)
                            .context("No unambiguous update available")?
                            .clone(),
                    ]
                } else {
                    plan.visible(&files)
                };
                for update in updates {
                    tasks.push((
                        update.previous.file,
                        Source::Community(Box::new(update.next)),
                    ));
                }
                catalog = Some(service);
                *local
            }
            Cmd::Status | Cmd::Search { .. } => unreachable!(),
        };
        let mut seen = std::collections::HashSet::new();
        for (file, _) in &tasks {
            asm_core::library::validate(file)?;
            ensure!(
                seen.insert(file.to_lowercase()),
                "Duplicate destination: {file}"
            );
        }
        let mut rows = Vec::new();
        let mut errors = Vec::new();
        for (file, source) in tasks {
            let result = async {
                let previous = files.iter().find(|s| s.file == file);
                let old = previous
                    .map(|_| lib()?.read(&file).map_err(Error::from))
                    .transpose()?;
                if old.is_some()
                    && !matches!((&source,&old),(Source::File(code),Some(before)) if code==before)
                {
                    self.confirm(&format!("Replace {file} and save a .bak backup?"))?;
                }
                if self.dry_run {
                    return Ok::<_, Error>(if old.is_some() {
                        "existing file"
                    } else {
                        "new file"
                    });
                }
                let code = match source {
                    Source::File(code) => code,
                    Source::Community(entry) => catalog
                        .as_mut()
                        .context("Missing catalog")?
                        .content(&entry)
                        .await
                        .map_err(Error::msg)?,
                };
                ensure!(
                    profiles::terminal(&base).map_err(Error::msg)? == (root.clone(), path.clone()),
                    "Library changed"
                );
                let target = if library.is_some() {
                    Library::existing(&path)?
                } else {
                    Library::open(&path)?
                };
                match (previous, old) {
                    (Some(item), Some(before)) if before != code => {
                        target.update_with_backup(item, &before, &code)?
                    }
                    (None, None) => target.save(&file, &code, None)?,
                    _ => target.verify_install(&file, &code)?,
                }
                if local {
                    return Ok("saved");
                }
                let installed = bridge
                    .install(&file, &code, || {
                        target
                            .verify_install(&file, &code)
                            .map_err(|e| e.to_string())
                    })
                    .await
                    .map_err(Error::msg)
                    .context("Saved locally, Affinity installation failed")?;
                Ok(if installed {
                    "installed"
                } else {
                    "saved locally, already in Affinity"
                })
            }
            .await;
            match result {
                Ok(state) => rows.push(json!({
                    "file": file, "state": state,
                    "target": if local { "library" } else { "library + Affinity" }
                })),
                Err(e) => errors.push(format!("{file}: {e:#}")),
            }
        }
        if !errors.is_empty() {
            bail!("{} succeeded. {}", rows.len(), errors.join(" | "));
        }
        Ok(rows)
    }
}
enum Source {
    File(String),
    Community(Box<Entry>),
}

async fn search(root: &Path, query: &str) -> Result<Vec<Value>> {
    let catalog = TerminalCatalog::load(root).await.map_err(Error::msg)?;
    let q = query.to_lowercase();
    Ok(catalog
        .catalog
        .entries
        .iter()
        .filter(|e| {
            [
                &e.name,
                &e.description,
                &e.author,
                &e.category,
                &stem(&e.name),
            ]
            .iter()
            .any(|field| field.to_lowercase().contains(&q))
        })
        .map(|e| {
            json!({
                "script":stem(&e.name), "name":e.name, "version":e.version,
                "author":e.author, "available":e.problem.is_none()
            })
        })
        .collect())
}
