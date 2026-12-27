import { useState } from "react";
import { Action, ActionPanel, Icon, List } from "@raycast/api";
import { usePromise } from "@raycast/utils";
import { called, hand, Job, NOTHING, only, selection, tinted } from "./lib";
import { Problem } from "./problem";

/** Something that also needs pages or a size typed. */
function Ask({ files, tool, title, hint, examples }: { files: string[]; tool: Job["tool"]; title: string; hint: string; examples: [string, string][] }) {
  const [text, setText] = useState("");
  const typed = text.trim();
  const rows = typed ? [[typed, ""] as [string, string], ...examples.filter(([e]) => e !== typed && e.startsWith(typed))] : examples;
  return (
    <List onSearchTextChange={setText} filtering={false} searchBarPlaceholder={hint}>
      <List.Section title={`${title}: ${called(files)}`} subtitle="Saved as a copy">
        {rows.map(([detail, note]) => (
          <List.Item
            key={detail}
            title={detail}
            subtitle={note}
            icon={tinted(Icon.Document)}
            actions={
              <ActionPanel>
                <Action title={title} icon={Icon.ArrowRight} onAction={() => hand({ files, tool, detail })} />
              </ActionPanel>
            }
          />
        ))}
      </List.Section>
    </List>
  );
}

const PAGES: [string, string][] = [["1", "The first page"], ["last", "The last page"], ["2-", "Everything after the first"], ["1-3, 5", "Several"]];
const SIZES: [string, string][] = [["5 MB", ""], ["2 MB", ""], ["1 MB", ""], ["500 KB", ""]];

export default function Pdf() {
  const { data, isLoading, error, revalidate } = usePromise(
    async () => {
      const s = await selection(), pdfs = only(s, "pdf");
      if (!pdfs.length) throw new Error(`There's no PDF selected. ${NOTHING}`);
      return { pdfs, all: s.files.filter((f) => f.kind === "pdf" || f.kind === "image").map((f) => f.path) };
    },
    [],
    { onError: () => {} },
  );
  if (!data) return <List isLoading={isLoading}>{error && <Problem title="No PDF" error={error} retry={revalidate} />}</List>;
  const files = data.pdfs;
  const item = (title: string, subtitle: string, icon: Icon, job: Partial<Job>, ask?: { hint: string; examples: [string, string][] }) => (
    <List.Item
      key={title}
      title={title}
      subtitle={subtitle}
      icon={tinted(icon)}
      actions={
        <ActionPanel>
          {ask ? <Action.Push title={title} icon={Icon.ArrowRight} target={<Ask files={files} tool={job.tool} title={title} {...ask} />} /> : <Action title={title} icon={Icon.ArrowRight} onAction={() => hand({ files, ...job })} />}
        </ActionPanel>
      }
    />
  );
  return (
    <List searchBarPlaceholder={`What to do with ${called(files)}`}>
      <List.Section title={called(files)} subtitle="Saved as a copy">
        {data.all.length > 1 && item("Combine", `All ${data.all.length} into one PDF, in name order`, Icon.PlusTopRightSquare, { files: data.all, to: "combined" })}
        {item("Compress", "Smaller file, same pages", Icon.ArrowsContract, { tool: "compress" })}
        {item("Compress to a Size", "For an upload or email limit", Icon.HardDrive, { tool: "compress" }, { hint: "2 MB, 500 KB…", examples: SIZES })}
        {item("Split", "One file for each page", Icon.Switch, { tool: "split" })}
        {item("Pull Out Pages", "Into a new PDF", Icon.Upload, { tool: "extract" }, { hint: "1-3, 5…", examples: PAGES })}
        {item("Delete Pages", "Keeps the rest", Icon.Trash, { tool: "delete" }, { hint: "1-3, 5…", examples: PAGES })}
        {item("Turn Right", "Every page", Icon.RotateClockwise, { tool: "rotate", detail: "right" })}
        {item("Turn Left", "Every page", Icon.RotateAntiClockwise, { tool: "rotate", detail: "left" })}
        {item("Turn Upside Down", "Every page", Icon.Repeat, { tool: "rotate", detail: "180" })}
      </List.Section>
    </List>
  );
}
