// Windows Codex 受管实例：注册包解析、包身份启动及实例确认。
/// 从商店包启动路径反推包的 `InstallLocation`。
///
/// 启动路径形如 `<InstallLocation>\app\ChatGPT.exe`，因此去掉两级即安装根目录；
/// 非商店路径返回 `None`。
///
/// 这里按文本解析而不是 `Path::parent()`：该函数只处理 Windows 路径，而
/// `Path::parent()` 在非 Windows 主机（单元测试）上不会把 `\` 当分隔符。
#[cfg(target_os = "windows")]
fn windowsapps_install_location_from_launch_path(launch_path: &Path) -> Option<String> {
    if !is_windowsapps_launch_path(launch_path) {
        return None;
    }
    let normalized = launch_path.to_string_lossy().replace('/', "\\");
    let trimmed = normalized.trim_end_matches('\\');
    let install_location = trimmed.rsplitn(3, '\\').nth(2)?;
    let text = install_location.trim().to_string();
    if text.is_empty() {
        return None;
    }
    Some(text)
}

#[cfg(target_os = "windows")]
#[derive(Debug, Clone, serde::Deserialize)]
struct CodexRegisteredLaunch {
    family_name: String,
    app_id: String,
    executable: String,
}

#[cfg(target_os = "windows")]
const CODEX_REGISTRATION_RESULT_PREFIX: &str = "COCKPIT_CODEX_REGISTRATION:";
#[cfg(target_os = "windows")]
const CODEX_PACKAGE_CLIENT_NOT_CREATED: &str = "CODEX_PACKAGE_CLIENT_NOT_CREATED: ";

#[cfg(target_os = "windows")]
fn is_codex_package_registration_changed(error: &str) -> bool {
    error == "CODEX_PACKAGE_REGISTRATION_CHANGED"
        || error.starts_with("CODEX_PACKAGE_REGISTRATION_CHANGED:")
}

/// Local manifest data is a launch hint, never proof of current registration.
/// The activation script still checks the registered family, application and exe.
#[cfg(target_os = "windows")]
fn codex_package_hint_from_manifest(path: &Path, text: &str) -> Option<CodexRegisteredLaunch> {
    let family_name = codex_store_package_family_from_path(path)?;
    let root = windowsapps_install_location_from_launch_path(path)?;
    let app_id = codex_manifest_app_id(Path::new(&root), path, text)?;
    Some(CodexRegisteredLaunch {
        family_name,
        app_id,
        executable: path.to_string_lossy().into_owned(),
    })
}

#[cfg(any(target_os = "windows", test))]
fn codex_manifest_app_id(root: &Path, path: &Path, text: &str) -> Option<String> {
    let expected = normalized_windows_path_text(path);
    codex_manifest_gui_entry(text, |relative| {
        normalized_windows_path_text(&root.join(relative)) == expected
    })
    .map(|(id, _)| id)
}

#[cfg(target_os = "windows")]
fn codex_package_hint_from_path(path: &Path) -> Option<CodexRegisteredLaunch> {
    let root = windowsapps_install_location_from_launch_path(path)?;
    let manifest = Path::new(&root).join("AppxManifest.xml");
    if !path.is_file() || std::fs::metadata(&manifest).ok()?.len() > 1024 * 1024 {
        return None;
    }
    let text = std::fs::read_to_string(manifest).ok()?;
    codex_package_hint_from_manifest(path, &text)
}

#[cfg(target_os = "windows")]
fn prepare_codex_package_launch(path: &Path) -> Result<Option<CodexRegisteredLaunch>, String> {
    let started = Instant::now();
    let hint = codex_package_hint_from_path(path);
    let source = if hint.is_some() {
        "local-manifest"
    } else {
        "registration-query"
    };
    let result = match hint {
        Some(package) => Ok(Some(package)),
        None => query_codex_registered_launch(path),
    };
    crate::modules::logger::log_info(&format!(
        "[Codex Start] entry preparation source={source} elapsed_ms={}",
        started.elapsed().as_millis()
    ));
    result
}

#[cfg(target_os = "windows")]
fn query_codex_registered_launch(path: &Path) -> Result<Option<CodexRegisteredLaunch>, String> {
    let started = Instant::now();
    let result = codex_launch_powershell_output(&build_codex_registered_launch_probe(path))
        .and_then(|output| parse_codex_registered_launch(&output));
    crate::modules::logger::log_info(&format!(
        "[Codex Start] registration query elapsed_ms={} success={}",
        started.elapsed().as_millis(),
        result.is_ok()
    ));
    result
}

/// Retry only registration validation failures emitted BEFORE activation. Never
/// retry an ambiguous activation failure, which could otherwise launch twice.
#[cfg(target_os = "windows")]
fn activate_codex_package_with_refresh(
    mut package: CodexRegisteredLaunch,
    mut activate: impl FnMut(&CodexRegisteredLaunch) -> Result<(), String>,
    refresh: impl FnOnce() -> Result<CodexRegisteredLaunch, String>,
) -> Result<CodexRegisteredLaunch, String> {
    let mut result = activate(&package);
    if result
        .as_ref()
        .is_err_and(|error| is_codex_package_registration_changed(error))
    {
        package = refresh()?;
        result = activate(&package);
    }
    if let Err(error) = result {
        if !error.starts_with("CODEX_ACTIVATION_UNCERTAIN:") {
            return Err(error);
        }
        #[cfg(target_os = "windows")]
        crate::modules::logger::log_warn(&format!(
            "[Codex Start] {error}; confirming target process without another activation"
        ));
    }
    Ok(package)
}

/// Include the publisher ID when resolving an updated package, not just its name.
#[cfg(target_os = "windows")]
fn codex_store_package_family_from_path(path: &Path) -> Option<String> {
    let normalized = normalized_windows_path_text(path);
    let directory = normalized
        .split(r"\windowsapps\")
        .nth(1)?
        .split('\\')
        .next()?;
    let (name_version, publisher) = directory.rsplit_once("__")?;
    let name = name_version.split('_').next()?;
    if name.is_empty() || publisher.is_empty() {
        return None;
    }
    Some(format!("{name}_{publisher}"))
}

/// WindowsApps is only a routing hint. Activation itself requires a registered
/// package AND a manifest Application whose executable matches the selected GUI.
#[cfg(target_os = "windows")]
fn build_codex_registered_launch_probe(launch_path: &Path) -> String {
    format!(
        r#"$ErrorActionPreference = 'Stop'
function Normalize-LaunchPath([string]$path) {{
  $path = $path.Replace('/', '\')
  if ($path.StartsWith('\\?\UNC\', [StringComparison]::OrdinalIgnoreCase)) {{ $path = '\\' + $path.Substring(8) }}
  elseif ($path.StartsWith('\\?\')) {{ $path = $path.Substring(4) }}
  return [IO.Path]::GetFullPath($path).TrimEnd('\')
}}
$target = Normalize-LaunchPath '{exe}'
$storeFamily = '{store_family}'
$packages = @({package_query} | Where-Object {{ $_.InstallLocation }} | Sort-Object Version -Descending)
$matches = @()
foreach ($pkg in $packages) {{
  $root = Normalize-LaunchPath $pkg.InstallLocation
  $exactRoot = $target.StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase)
  if (-not $exactRoot -and (-not $storeFamily -or $pkg.PackageFamilyName -ine $storeFamily)) {{ continue }}
  $manifest = Get-AppxPackageManifest -Package $pkg -ErrorAction Stop
  foreach ($application in $manifest.Package.Applications.Application) {{
    if ($application.Id -ieq '{companion_id}') {{ continue }}
    $relative = [string]$application.Executable
    if (-not $relative -or [IO.Path]::IsPathRooted($relative)) {{ continue }}
    $candidate = [IO.Path]::GetFullPath((Join-Path $root $relative))
    if (-not $candidate.StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase)) {{ continue }}
    $isTarget = $candidate -ieq $target
    $isUpdatedGui = $storeFamily -and $pkg.PackageFamilyName -ieq $storeFamily -and [IO.Path]::GetFileName($candidate) -ieq 'ChatGPT.exe'
    if (($isTarget -or $isUpdatedGui) -and (Test-Path -LiteralPath $candidate -PathType Leaf) -and $application.Id) {{
      $matches += [PSCustomObject]@{{ family_name = [string]$pkg.PackageFamilyName; app_id = [string]$application.Id; executable = $candidate }}
    }}
  }}
  if ($matches.Count -gt 0) {{ break }}
}}
if ($matches.Count -gt 1) {{ throw 'Ambiguous registered Codex GUI applications' }}
if ($matches.Count -eq 1) {{ $payload = $matches[0] | ConvertTo-Json -Compress }} else {{ $payload = 'null' }}
Write-Output ('{result_prefix}' + $payload)"#,
        exe = escape_powershell_single_quoted(&launch_path.to_string_lossy()),
        result_prefix = CODEX_REGISTRATION_RESULT_PREFIX,
        companion_id = CODEX_SKYDIVE_APP_ID,
        package_query = codex_store_package_family_from_path(launch_path)
            .map(|family| format!(
                "Get-AppxPackage -Name '{}' -ErrorAction Stop",
                escape_powershell_single_quoted(family.rsplit_once('_').unwrap().0)
            ))
            .unwrap_or_else(|| "Get-AppxPackage -ErrorAction Stop".into()),
        store_family = escape_powershell_single_quoted(
            &codex_store_package_family_from_path(launch_path).unwrap_or_default()
        ),
    )
}

#[cfg(target_os = "windows")]
fn codex_launch_powershell_output(script: &str) -> Result<String, String> {
    // This helper drains pipes concurrently and bounds both process and pipe waits.
    // Do not log the script: it can contain per-account proxy credentials.
    for executable in windows_powershell_executable_candidates_for_host() {
        let mut command = build_powershell_command(&executable, &["-Command", script]);
        match crate::modules::process_timeout::output_with_timeout(
            &mut command,
            Duration::from_secs(15),
        ) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => {
                return Err(format!(
                    "CODEX_ACTIVATION_UNCERTAIN: PowerShell timed out: {error}"
                ))
            }
            Err(error) => return Err(format!("PowerShell launch/probe failed: {error}")),
            Ok(output) => {
                if !output.status.success() {
                    if String::from_utf8_lossy(&output.stdout)
                        .lines()
                        .any(|line| line.trim() == "CODEX_PACKAGE_REGISTRATION_CHANGED")
                    {
                        return Err("CODEX_PACKAGE_REGISTRATION_CHANGED: registration validation failed before activation".into());
                    }
                    return Err(format!(
                        "PowerShell launch/probe failed: status={}, stderr={}",
                        output.status,
                        String::from_utf8_lossy(&output.stderr)
                            .trim()
                            .chars()
                            .take(600)
                            .collect::<String>()
                    ));
                }
                return Ok(String::from_utf8_lossy(&output.stdout).trim().to_string());
            }
        }
    }
    Err("PowerShell executable not found".to_string())
}

#[cfg(target_os = "windows")]
fn parse_codex_registered_launch(output: &str) -> Result<Option<CodexRegisteredLaunch>, String> {
    let mut records = output.lines().filter_map(|line| {
        line.trim()
            .trim_start_matches('\u{feff}')
            .strip_prefix(CODEX_REGISTRATION_RESULT_PREFIX)
    });
    let payload = records.next().ok_or("Missing Codex package registration result")?;
    if records.next().is_some() {
        return Err("Multiple Codex package registration results".to_string());
    }
    let registered: Option<CodexRegisteredLaunch> =
        serde_json::from_str(payload)
            .map_err(|error| format!("Invalid package registration response: {error}"))?;
    if let Some(package) = &registered {
        if package.family_name.trim().is_empty()
            || package.app_id.trim().is_empty()
            || !is_chatgpt_store_gui_exe(Path::new(&package.executable))
        {
            return Err("Invalid registered Codex GUI application".to_string());
        }
    }
    Ok(registered)
}

#[cfg(target_os = "windows")]
#[derive(Debug, PartialEq)]
enum CodexManagedLaunchRoute {
    PackageIdentity,
    DirectExe,
}

#[cfg(target_os = "windows")]
fn codex_managed_launch_route(
    configured: &Path,
    registered: Option<&CodexRegisteredLaunch>,
) -> Result<CodexManagedLaunchRoute, String> {
    if registered.is_some() {
        Ok(CodexManagedLaunchRoute::PackageIdentity)
    } else if is_windowsapps_launch_path(configured) {
        Err("No matching registered Codex GUI package".to_string())
    } else {
        Ok(CodexManagedLaunchRoute::DirectExe)
    }
}

/// Use the selected profile exactly once, even if saved extra arguments contain
/// an old --user-data-dir. Both direct and packaged launches share this builder.
#[cfg(target_os = "windows")]
fn build_codex_windows_profile_args(
    extra_args: &[String],
    app_user_data_dir: Option<&Path>,
) -> Vec<String> {
    let mut args = Vec::new();
    let mut input = build_codex_app_launch_args(extra_args).into_iter();
    while let Some(arg) = input.next() {
        if arg == "--user-data-dir" {
            let _ = input.next();
        } else if !arg.starts_with("--user-data-dir=") {
            args.push(arg);
        }
    }
    if let Some(app_user_data_dir) = app_user_data_dir {
        args.push(format!(
            "--user-data-dir={}",
            app_user_data_dir.to_string_lossy()
        ));
    }
    args
}

#[cfg(target_os = "windows")]
fn codex_package_launch_request(
    package: &CodexRegisteredLaunch,
    codex_home: Option<&str>,
    app_user_data_dir: Option<&Path>,
    extra_args: &[String],
    env: &[(String, String)],
    desktop_cli: Option<&Path>,
    receipt: &codex_package_launcher::PendingReceipt,
) -> codex_package_launcher::LaunchRequest {
    codex_package_launcher::LaunchRequest {
        family_name: package.family_name.clone(),
        app_id: package.app_id.clone(),
        executable: package.executable.clone(),
        args: build_codex_windows_profile_args(extra_args, app_user_data_dir),
        env: env.to_vec(),
        codex_home: codex_home.map(str::to_string),
        app_user_data_dir: app_user_data_dir.map(|path| path.to_string_lossy().into_owned()),
        desktop_cli: desktop_cli.map(Path::to_path_buf),
        result_path: receipt.path.clone(),
        nonce: receipt.nonce.clone(),
        verify_only: false,
    }
}

/// Invoke only the windowless host helper. Package activation rebuilds the
/// environment, so carry the payload explicitly; never persist it to a file.
/// Keep the default child policy here. The helper assigns package identity
/// only to the verified client, without forcing it on external apps (#4229).
#[cfg(target_os = "windows")]
fn build_codex_package_activation_script(
    request: &codex_package_launcher::LaunchRequest,
    helper: &Path,
) -> Result<String, String> {
    use base64::{engine::general_purpose, Engine};
    let payload = general_purpose::STANDARD
        .encode(serde_json::to_vec(request).map_err(|error| error.to_string())?);
    if payload.len() > 30000 {
        return Err("Codex launch environment exceeds the helper limit".into());
    }
    Ok(format!(
        r#"$ErrorActionPreference = 'Stop'
$activationClock = [Diagnostics.Stopwatch]::StartNew()
try {{
  Invoke-CommandInDesktopPackage -PackageFamilyName '{family}' -AppId '{app_id}' -Command '{helper}' -Args '{helper_arg} {payload}'
  Write-Output ('CODEX_LAUNCH_TIMING activation_ms=' + $activationClock.ElapsedMilliseconds)
}} catch {{
  $exception = $_.Exception
  while ($exception) {{
    if ($exception.HResult -in @(-2147023728, -2147024894, -2147024893)) {{
      Write-Output 'CODEX_PACKAGE_REGISTRATION_CHANGED'
      exit 1
    }}
    $exception = $exception.InnerException
  }}
  [Console]::Error.WriteLine('Codex package activation failed')
  exit 1
}}"#,
        helper_arg = codex_package_launcher::HELPER_ARG,
        payload = payload,
        family = escape_powershell_single_quoted(&request.family_name),
        app_id = escape_powershell_single_quoted(&request.app_id),
        helper = escape_powershell_single_quoted(&helper.to_string_lossy()),
    ))
}

#[cfg(target_os = "windows")]
fn launch_codex_via_package_identity(
    package: &CodexRegisteredLaunch,
    codex_home: &str,
    app_user_data_dir: &Path,
    extra_args: &[String],
    extra_env: &[(String, String)],
) -> Result<u32, String> {
    let mut env: Vec<(String, String)> = managed_proxy_env_pairs()
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    env.extend_from_slice(extra_env);
    run_codex_package_activation(
        package,
        Some(codex_home),
        Some(app_user_data_dir),
        extra_args,
        &env,
        None,
    )
    .map_err(|error| match error.strip_prefix(CODEX_PACKAGE_CLIENT_NOT_CREATED) {
        Some(message) => message.to_owned(),
        None => error,
    })
}

#[cfg(target_os = "windows")]
fn run_codex_package_activation(
    package: &CodexRegisteredLaunch,
    codex_home: Option<&str>,
    app_user_data_dir: Option<&Path>,
    extra_args: &[String],
    env: &[(String, String)],
    desktop_cli: Option<&Path>,
) -> Result<u32, String> {
    use codex_package_launcher::PendingReceipt;
    let helper = process_codex_windows_vcruntime::prepare_package_helper()?;
    let receipt = PendingReceipt::new().map_err(|error| error.to_string())?;
    let request = codex_package_launch_request(
        package,
        codex_home,
        app_user_data_dir,
        extra_args,
        env,
        desktop_cli,
        &receipt,
    );
    let script = build_codex_package_activation_script(&request, &helper.path)?;
    let started = Instant::now();
    let activation = codex_launch_powershell_output(&script);
    if let Ok(output) = &activation {
        for line in output
            .lines()
            .filter_map(|line| line.strip_prefix("CODEX_LAUNCH_TIMING "))
        {
            if let Some(value) = line.strip_prefix("activation_ms=") {
                if value.parse::<u64>().is_ok() {
                    crate::modules::logger::log_info(&format!(
                        "[Codex Start] activation_ms={value}"
                    ));
                }
            }
        }
    }
    let wait = if activation.is_ok()
        || activation
            .as_ref()
            .is_err_and(|error| error.starts_with("CODEX_ACTIVATION_UNCERTAIN:"))
    {
        Duration::from_secs(5)
    } else {
        Duration::from_millis(100)
    };
    let result = resolve_codex_package_activation_reply(receipt.wait(wait), activation);
    crate::modules::logger::log_info(&format!(
        "[Codex Start] activation command elapsed_ms={} success={}",
        started.elapsed().as_millis(),
        result.is_ok()
    ));
    result
}

#[cfg(target_os = "windows")]
fn resolve_codex_package_activation_reply(
    reply: Option<codex_package_launcher::LaunchReply>,
    activation: Result<String, String>,
) -> Result<u32, String> {
    use codex_package_launcher::LaunchReply;
    match reply {
        Some(LaunchReply::Spawned { pid, validation_us, helper_has_console }) => {
            crate::modules::logger::log_info(&format!("[Codex Start] native package validation_us={validation_us} helper_has_console={helper_has_console} spawned_pid={pid}"));
            Ok(pid)
        }
        Some(LaunchReply::EntryStale) => Err("CODEX_PACKAGE_REGISTRATION_CHANGED: native package entry validation failed before client creation".into()),
        // A verified failure receipt is emitted only before a client PID exists.
        Some(LaunchReply::Failed { message }) => Err(format!("{CODEX_PACKAGE_CLIENT_NOT_CREATED}{message}")),
        Some(LaunchReply::Validated { .. }) => Err("Unexpected validation-only helper reply".into()),
        None => match activation {
            Err(error) if is_codex_package_registration_changed(&error)
                || error.starts_with("CODEX_ACTIVATION_UNCERTAIN:") => Err(error),
            Err(error) => Err(format!("CODEX_ACTIVATION_UNCERTAIN: {error}")),
            Ok(_) => Err("CODEX_ACTIVATION_UNCERTAIN: no helper receipt; client creation may already have occurred".into()),
        }
    }
}

#[cfg(target_os = "windows")]
fn read_windows_process_package_family(
    handle: windows::Win32::Foundation::HANDLE,
    pid: u32,
) -> Result<String, String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
    use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
    unsafe {
        let mut size = 0;
        let status = GetPackageFamilyName(handle, &mut size, PWSTR::null());
        if status != ERROR_INSUFFICIENT_BUFFER || size == 0 || size > 32768 {
            return Err(format!("GetPackageFamilyName pid={pid}: win32={}", status.0));
        }
        let mut buffer = vec![0u16; size as usize];
        let status = GetPackageFamilyName(handle, &mut size, PWSTR(buffer.as_mut_ptr()));
        if status != ERROR_SUCCESS {
            return Err(format!("GetPackageFamilyName pid={pid}: win32={}", status.0));
        }
        Ok(String::from_utf16_lossy(
            &buffer[..buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len())],
        ))
    }
}

#[cfg(target_os = "windows")]
fn verify_codex_process_package(pid: u32, expected_family: &str) -> Result<(), String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|error| format!("OpenProcess pid={pid}: {error}"))?;
        let result = (|| {
            let actual = read_windows_process_package_family(handle, pid)?;
            if !actual.eq_ignore_ascii_case(expected_family) {
                return Err(format!(
                    "Package mismatch pid={pid}: expected={expected_family}, actual={actual}"
                ));
            }
            let mut exit_code = 0;
            GetExitCodeProcess(handle, &mut exit_code).map_err(|error| error.to_string())?;
            if exit_code != 259 {
                return Err(format!("Codex exited pid={pid}: exit_code={exit_code}"));
            }
            Ok(())
        })();
        let _ = CloseHandle(handle);
        result
    }
}

#[cfg(target_os = "windows")]
fn codex_managed_launch_candidate(
    entries: &[(u32, Option<String>)],
    target: &str,
    before: &HashSet<u32>,
) -> Option<u32> {
    // Never accept missing/default user-data directories or a pre-existing PID.
    collect_matching_pids_by_user_data_dir(entries, target, false)
        .into_iter()
        .filter(|pid| !before.contains(pid))
        .min()
}

#[cfg(target_os = "windows")]
fn launch_windows_codex_managed_instance(
    configured: &Path,
    codex_home: &str,
    app_user_data_dir: &Path,
    extra_args: &[String],
    extra_env: &[(String, String)],
) -> Result<u32, String> {
    let fail = |path: &Path, stage: &str, error: &str| {
        codex_managed_store_launch_unsafe_error(
            "not attempted for registered Store packages",
            error,
            &format!(
                "launch_path={}; launch_stage={stage}; codex_home={codex_home}",
                path.display()
            ),
        )
    };
    // Query registration even for packages installed outside WindowsApps. Failure
    // to query is not evidence of an unpackaged executable: fail closed.
    if configured
        .to_string_lossy()
        .to_ascii_lowercase()
        .starts_with("shell:")
    {
        return Err(fail(
            configured,
            "registration",
            "Re-detect the executable path; shell aliases cannot isolate managed profiles",
        ));
    }
    let mut package = prepare_codex_package_launch(configured)
        .map_err(|error| fail(configured, "registration", &error))?;
    let route = codex_managed_launch_route(configured, package.as_ref())
        .map_err(|error| fail(configured, "registration", &error))?;
    let mut launch_path = package
        .as_ref()
        .map(|p| PathBuf::from(&p.executable))
        .unwrap_or_else(|| configured.to_path_buf());
    if normalized_windows_path_text(&launch_path) != normalized_windows_path_text(configured) {
        update_app_path_in_config("codex", &launch_path, &configured.to_string_lossy());
    }
    let before: HashSet<u32> =
        collect_codex_process_entries_from_sysinfo_fallback(&launch_path.to_string_lossy())
            .into_iter()
            .map(|(pid, _)| pid)
            .collect();
    let mut receipt_pid = None;
    let mut child = if route == CodexManagedLaunchRoute::PackageIdentity {
        let registered = package.as_ref().expect("registered package route");
        crate::modules::logger::log_info(&format!(
            "[Codex Start] strategy=package-identity family={} app_id={} launch_path={}",
            registered.family_name,
            registered.app_id,
            launch_path.display()
        ));
        let confirmed = activate_codex_package_with_refresh(
            registered.clone(),
            |package| {
                launch_codex_via_package_identity(
                    package,
                    codex_home,
                    app_user_data_dir,
                    extra_args,
                    extra_env,
                ).map(|pid| { receipt_pid = Some(pid); })
            },
            || {
                query_codex_registered_launch(configured)?
                    .ok_or_else(|| "No registered Codex GUI application".into())
            },
        )
        .map_err(|error| fail(&launch_path, "activation", &error))?;
        launch_path = PathBuf::from(&confirmed.executable);
        if normalized_windows_path_text(&launch_path) != normalized_windows_path_text(configured) {
            update_app_path_in_config("codex", &launch_path, &configured.to_string_lossy());
        }
        package = Some(confirmed);
        None
    } else {
        Some(
            spawn_command_with_trace(&mut build_windows_codex_instance_command(
                &launch_path,
                codex_home,
                app_user_data_dir,
                extra_args,
                extra_env,
            ))
            .map_err(|error| format!("Codex launch failed: {error}"))?,
        )
    };
    let expected = launch_path.to_string_lossy();
    let target = normalize_path_for_compare(&app_user_data_dir.to_string_lossy());
    if receipt_pid.is_none() {
        receipt_pid = child.as_ref().map(|child| child.id());
    }
    let started = Instant::now();
    let mut stable_pid = None;
    let mut stable_since = Instant::now();
    let mut last_error = "No matching managed Codex process".to_string();
    let mut first_candidate_ms = None;
    while started.elapsed() < Duration::from_secs(15) {
        if let Some(child) = child.as_mut() {
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                // A successful launcher exit can hand off to the real client.
                if !status.success() {
                    return Err(format!("Codex exited before startup confirmation: {status}"));
                }
            }
        }
        let entries = collect_codex_process_entries_from_sysinfo_fallback(&expected);
        let candidate = codex_receipt_candidate(receipt_pid, &before, |pid| {
            verify_codex_launch_receipt_pid(pid, &expected, package.as_ref().map(|p| p.family_name.as_str()))
        }).or_else(|| codex_managed_launch_candidate(&entries, &target, &before));
        let candidate = candidate.filter(|pid| is_pid_running(*pid));
        if candidate.is_some() && first_candidate_ms.is_none() {
            first_candidate_ms = Some(started.elapsed().as_millis());
            crate::modules::logger::log_info(&format!(
                "[Codex Start] first managed process elapsed_ms={}",
                first_candidate_ms.unwrap()
            ));
        }
        if candidate != stable_pid {
            stable_pid = candidate;
            stable_since = Instant::now();
        }
        if let Some(pid) = candidate {
            let identity = package
                .as_ref()
                .map(|p| verify_codex_process_package(pid, &p.family_name))
                .unwrap_or(Ok(()));
            match identity {
                Ok(()) if stable_since.elapsed() >= Duration::from_millis(750) => {
                    crate::modules::logger::log_info(&format!("[Codex Start] managed instance confirmed pid={pid} package={} elapsed_ms={}", package.as_ref().map(|p| p.family_name.as_str()).unwrap_or("unpackaged"), started.elapsed().as_millis()));
                    return Ok(pid);
                }
                Err(error) => {
                    last_error = error;
                    stable_since = Instant::now();
                }
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(250));
    }
    crate::modules::logger::log_warn(&format!(
        "[Codex Start] confirmation failed launch_path={} error={last_error}",
        launch_path.display()
    ));
    Err(format!("CODEX_START_CONFIRMATION_UNCERTAIN:{}", serde_json::json!({
        "beforePids": before, "reason": last_error
    })))
}

#[cfg(test)]
mod codex_store_manifest_tests {
    use super::*;

    const ROOT: &str =
        r"C:\Program Files\WindowsApps\OpenAI.Codex_26.1215.4371.0_x64__2p2nqsd0c76g0";
    const APP: &str = r#"<Application Id="App" Executable="app/ChatGPT.exe" EntryPoint="Windows.FullTrustApplication"/>"#;
    const SKYDIVE: &str = r#"<Application Id="Skydive" Executable="app/ChatGPT.exe" EntryPoint="Windows.FullTrustApplication" uap10:Parameters="--open-skydive"/>"#;

    fn manifest(apps: &str) -> String {
        format!(
            r#"<Package xmlns:uap10="http://schemas.microsoft.com/appx/manifest/uap/windows10/10"><Applications>{apps}</Applications></Package>"#
        )
    }

    fn id(xml: &str) -> Option<String> {
        codex_manifest_app_id(
            Path::new(ROOT),
            &Path::new(ROOT).join("app/ChatGPT.exe"),
            xml,
        )
    }

    #[test]
    fn shared_chatgpt_executable_resolves_to_main_app_in_either_order() {
        for apps in [format!("{APP}{SKYDIVE}"), format!("{SKYDIVE}{APP}")] {
            let xml = manifest(&apps);
            assert_eq!(
                appx_manifest_gui_executable_from_text(&xml).as_deref(),
                Some("app/ChatGPT.exe")
            );
            assert_eq!(id(&xml).as_deref(), Some("App"));
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn package_activation_does_not_force_identity_on_the_process_tree() {
        let package = CodexRegisteredLaunch {
            family_name: "TestFamily".into(),
            app_id: "App".into(),
            executable: Path::new(ROOT)
                .join("app/ChatGPT.exe")
                .display()
                .to_string(),
        };
        let receipt = codex_package_launcher::PendingReceipt::new().unwrap();
        let request = codex_package_launch_request(&package, None, None, &[], &[], None, &receipt);
        let script =
            build_codex_package_activation_script(&request, Path::new(r"C:\Test Helper.exe"))
                .unwrap();
        assert!(script.contains("Invoke-CommandInDesktopPackage -PackageFamilyName 'TestFamily'"));
        assert!(script.contains(r"-AppId 'App' -Command 'C:\Test Helper.exe'"));
        assert!(!script.to_ascii_lowercase().contains("-preventbreakaway"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn registered_probe_selects_main_entry_after_store_update() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("WindowsApps");
        let current = store.join("OpenAI.Codex_26.1215.4371.0_x64__2p2nqsd0c76g0");
        let old = store.join("OpenAI.Codex_26.1215.2850.0_x64__2p2nqsd0c76g0");
        let exe = current.join(r"app\ChatGPT.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, []).unwrap();
        // Substitute only the two Store cmdlets. Exercise the emitted PowerShell,
        // including path matching and the ambiguity check, without activating an app.
        let fixture = format!(
            r#"function Get-AppxPackage {{
  [pscustomobject]@{{ InstallLocation='{root}'; PackageFamilyName='OpenAI.Codex_2p2nqsd0c76g0'; Version='26.1215.4371.0' }}
}}
function Get-AppxPackageManifest {{ [xml]'{xml}' }}"#,
            root = escape_powershell_single_quoted(&current.to_string_lossy()),
            xml = manifest(&format!("{SKYDIVE}{APP}")),
        );
        for path in [exe.clone(), old.join(r"app\ChatGPT.exe")] {
            let probe = build_codex_registered_launch_probe(&path);
            let output = codex_launch_powershell_output(&format!("{fixture}\n{probe}")).unwrap();
            let launch = parse_codex_registered_launch(&output).unwrap().unwrap();
            assert_eq!(launch.app_id, "App");
            assert_eq!(Path::new(&launch.executable), exe);
        }
    }

    #[test]
    fn preserves_older_ids_and_rejects_unresolved_duplicates_or_wrong_paths() {
        let older = r#"<Application Id="Desktop" Executable="App\CHATGPT.EXE"/>"#;
        assert_eq!(id(&manifest(older)).as_deref(), Some("Desktop"));
        let conflict = manifest(&format!("{APP}{older}"));
        assert!(id(&conflict).is_none());
        assert!(appx_manifest_gui_executable_from_text(&conflict).is_none());
        for entry in [
            SKYDIVE,
            r#"<Application Id="App" Executable="../app/ChatGPT.exe"/>"#,
            r#"<Application Id="App" Executable="app/resources/codex.exe"/>"#,
        ] {
            assert!(id(&manifest(entry)).is_none());
            assert!(appx_manifest_gui_executable_from_text(&manifest(entry)).is_none());
        }
        assert!(id(&manifest(
            r#"<Application Id="App" Executable="other/ChatGPT.exe"/>"#
        ))
        .is_none());
    }
}
