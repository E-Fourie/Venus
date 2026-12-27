import { useState } from "react";
import { Action, ActionPanel, Icon, List } from "@raycast/api";
import { usePromise } from "@raycast/utils";
import { called, hand, NOTHING, only, selection, tinted } from "./lib";
import { Problem } from "./problem";

const USUAL: [string, string][] = [
  ["50%", "Half as wide and tall"], ["25%", "A quarter as wide and tall"], ["1920", "Longest side, in pixels: full screen"], ["1200", "Longest side: websites and email"], ["600", "Longest side: small"],
  ["2 MB", "The best quality that fits"], ["1 MB", "The best quality that fits"], ["500 KB", "The best quality that fits"], ["100 KB", "The best quality that fits"],
];
/** What a typed size means, or null if it isn't one yet. Venus reads it properly; this only describes it. */
function describe(s: string): string | null {
  const t = s.toLowerCase().replace(/[\s,]/g, "").replace("×", "x");
  if (/^\d+(\.\d+)?%$/.test(t)) return "Of its size now";
  if (/^\d+(px)?$/.test(t)) return "Longest side, in pixels. Add w or h for the width or height, or KB for a file size";
  if (/^\d+w$/.test(t)) return "Wide, in pixels";
  if (/^\d+h$/.test(t)) return "High, in pixels";
  if (/^\d+x\d+$/.test(t)) return "Fits inside this, keeping its shape";
  if (/^\d+(\.\d+)?(kb?|mb?)$/.test(t)) return "The best quality that fits";
  return null;
}

export function Sizes({ files, to }: { files: string[]; to?: string }) {
  const [text, setText] = useState("");
  const typed = text.trim(), means = describe(typed);
  const list = typed ? [...(means ? [[typed, means] as [string, string]] : []), ...USUAL.filter(([s]) => s !== typed && s.toLowerCase().replace(" ", "").startsWith(typed.toLowerCase().replace(" ", "")))] : USUAL;
  return (
    <List onSearchTextChange={setText} filtering={false} searchBarPlaceholder="50%, 1200, 1200w, 800h, 1200x800, 500 KB…">
      <List.EmptyView icon={tinted(Icon.ArrowsContract)} title="Type a size" description="For example 50%, 1200, 1200x800 or 500 KB" />
      <List.Section title={`Resize ${called(files)}`} subtitle="Saved next to the original">
        {list.map(([size, note]) => (
          <List.Item
            key={size}
            title={size}
            subtitle={note}
            icon={tinted(/b$/i.test(size) ? Icon.HardDrive : Icon.ArrowsContract)}
            actions={
              <ActionPanel>
                <Action title={`Resize to ${size}`} icon={Icon.ArrowRight} onAction={() => hand({ files, to, size })} />
              </ActionPanel>
            }
          />
        ))}
      </List.Section>
    </List>
  );
}

export default function Resize() {
  const { data, isLoading, error, revalidate } = usePromise(
    async () => {
      const images = only(await selection(), "image");
      if (!images.length) throw new Error(`There's no image selected. ${NOTHING}`);
      return images;
    },
    [],
    { onError: () => {} },
  );
  if (data) return <Sizes files={data} />;
  return <List isLoading={isLoading}>{error && <Problem title="Nothing to resize" error={error} retry={revalidate} />}</List>;
}
