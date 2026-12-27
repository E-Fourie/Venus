// Everything is done by the Venus app; this finds it, asks it, and shows what it says.
import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { Cache, closeMainWindow, environment, getPreferenceValues, getSelectedFinderItems, Icon, launchCommand, LaunchType, open, popToRoot, showHUD, showInFinder, showToast, Toast } from "@raycast/api";

export const NOTHING = "Click a file in Finder first, then open Raycast.";
/** Venus rose, lighter on dark so it stays readable. */
export const tinted = (source: Icon) => ({ source, tintColor: { light: "#CF2F62", dark: "#FF9A6B" } });

function app(): string {
  const places = ["/Applications/Venus.app", path.join(os.homedir(), "Applications/Venus.app")].map((a) => `${a}/Contents/MacOS/Venus`);
  try {
    // left by the app when it added this extension
    places.unshift(JSON.parse(fs.readFileSync(path.join(environment.assetsPath, "../venus.json"), "utf8")).app);
  } catch {
    // added some other way
  }
  const found = places.find((p) => fs.existsSync(p));
  if (!found) throw new Error("The Venus app isn't on this Mac. Get it from github.com/E-Fourie/Venus.");
  return found;
}
let synced = false;
let newest: string | undefined;
/** Mentions a new version, once a day. */
function news(): string {
  const cache = new Cache(), today = new Date().toDateString();
  if (!newest || cache.get("told") === today) return "";
  cache.set("told", today);
  return `. Venus ${newest} is out: run Update Venus`;
}
/** Run Venus. With `input`, that's given to it as if piped in. */
export function venus(args: string[], input?: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const bin = app();
    const child = execFile(bin, args, { maxBuffer: 32 << 20 }, (e, out, err) => (e && !out ? reject(new Error(err.trim() || e.message)) : resolve(out)));
    child.stdin?.end(input ?? "");
    if (!synced) {
      synced = true;
      // A newer app brings a newer extension, and says if there's a newer one still
      execFile(bin, ["raycast", "sync"], (_, out) => (newest = /^UPDATE (\S+)/m.exec(out ?? "")?.[1]));
    }
  });
}

export interface Type {
  id: string;
  name: string;
  note: string;
  model: boolean;
  dna: boolean;
  files: string[];
}
export interface Selection {
  /** what to say when they're not all one type, so can't be converted together */
  mixed: string | null;
  /** whether they can all go in one PDF, mixed or not */
  together: boolean;
  files: { path: string; kind: "image" | "pdf" | "doc" | "slides" | "sheet" | "model" | "dna" }[];
  types: Type[];
}
export const only = (s: Selection | undefined, kind: string) => (s?.files ?? []).filter((f) => f.kind === kind).map((f) => f.path);
export const called = (files: string[]) => (files.length === 1 ? path.basename(files[0]) : `${files.length} files`);

/** What's selected in Finder, and what it can become. */
export async function selection(): Promise<Selection> {
  let items: string[] = [];
  try {
    items = (await getSelectedFinderItems()).map((x) => x.path.replace(/\/$/, ""));
  } catch {
    // Finder isn't in front, or nothing is selected
  }
  if (!items.length) throw new Error(NOTHING);
  const s: Selection = JSON.parse(await venus(["types", "--json", "--", ...items]));
  if (!s.files.length) throw new Error(items.length === 1 ? `Venus can't convert ${path.basename(items[0])}.` : "Venus can't convert any of these.");
  return s;
}

export interface Job {
  files: string[];
  /** a type, "combined" for one PDF, or nothing to keep the type and only resize */
  to?: string;
  size?: string;
  /** a PDF or sequence tool, and the pages, size or turn that goes with it */
  tool?: "revcomp" | "rna" | "dna" | "protein" | "compress" | "split" | "extract" | "delete" | "rotate";
  detail?: string;
}
/** Convert with a running toast, then say where it went. */
export async function convert({ files, to, size, tool, detail }: Job): Promise<void> {
  const toast = await showToast({ style: Toast.Style.Animated, title: tool ? "Working…" : "Converting…", message: called(files) });
  // Word and the others may ask for permission the first time, behind other windows.
  const hint = setTimeout(() => (toast.message = "Still going. If an app is asking for permission, allow it."), 15_000);
  const quality = getPreferenceValues<{ quality?: string }>().quality || "90";
  const saved: string[] = [], failed: { file: string; why: string }[] = [];
  const ask = async (args: string[], list: string[]) => {
    try {
      const r = JSON.parse(await venus([...args, "--json", "--", ...list]));
      saved.push(...r.saved);
      failed.push(...r.failed);
    } catch (e) {
      failed.push({ file: list[0], why: (e as Error).message });
    }
  };
  if (to === "combined") await ask(["combine"], files);
  else
    for (const [i, f] of files.entries()) {
      if (files.length > 1) toast.message = `${i + 1} of ${files.length}: ${path.basename(f)}`;
      if (tool) await ask([tool, ...(detail ? (tool === "compress" ? ["--size", detail] : [detail]) : [])], [f]);
      else await ask(["convert", "--quality", quality, ...(to ? ["--to", to] : []), ...(size ? ["--size", size] : [])], [f]);
    }
  clearTimeout(hint);
  if (!failed.length) {
    await toast.hide();
    await showHUD(`Saved ${called(saved)}${news()}`);
    return;
  }
  toast.style = Toast.Style.Failure;
  toast.title = saved.length ? `Saved ${saved.length}, ${failed.length} didn't work` : `Couldn't change ${called(failed.map((f) => f.file))}`;
  toast.message = failed[0].why;
  if (saved.length) toast.primaryAction = { title: "Show in Finder", onAction: () => showInFinder(saved[0]) };
  else if (files.length === 1) toast.primaryAction = { title: "Open the File", onAction: () => open(files[0]) };
}

/**
 * Run a job in a command of its own. Raycast stops a command with a window soon after the window closes, which would
 * cut off a long document; one without a window runs until it's done.
 */
export async function hand(job: Job): Promise<void> {
  await closeMainWindow();
  try {
    await launchCommand({ name: "to-pdf", type: LaunchType.UserInitiated, context: { ...job } });
  } catch {
    await convert(job); // Convert to PDF is turned off in Raycast's settings
  }
  await popToRoot();
}

/** The one-step commands: Convert to PDF, JPG or PNG. The others hand their choice to one of these. */
export async function quick(to: string, job?: Job): Promise<void> {
  if (job?.files) return convert(job);
  try {
    const s = await selection();
    if (s.mixed) throw new Error(s.mixed);
    const t = s.types.find((x) => x.id === to);
    if (!t) throw new Error(`${s.files.length === 1 ? `${path.basename(s.files[0].path)} can't` : "None of these can"} be saved as ${to.toUpperCase()}, or already ${s.files.length === 1 ? "is" : "are"}.`);
    await convert({ files: t.files, to });
  } catch (e) {
    await showToast({ style: Toast.Style.Failure, title: "Nothing converted", message: (e as Error).message });
  }
}
