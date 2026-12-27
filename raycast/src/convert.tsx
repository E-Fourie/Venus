import { Action, ActionPanel, Icon, List } from "@raycast/api";
import { usePromise } from "@raycast/utils";
import { called, hand, only, selection, tinted } from "./lib";
import { Problem } from "./problem";
import { Sizes } from "./resize";

export default function Convert() {
  const { data, isLoading, error, revalidate } = usePromise(selection, [], { onError: () => {} });
  const files = data?.files ?? [], images = only(data, "image"), what = called(files.map((f) => f.path));
  return (
    <List isLoading={isLoading} searchBarPlaceholder={data ? `Convert ${what} to…` : "Convert to…"}>
      {error ? (
        <Problem title="Nothing to convert" error={error} retry={revalidate} />
      ) : (
        <List.Section title={files.length ? what : ""} subtitle="Saved next to the original">
          {data?.types.map((t) => (
            <List.Item
              key={t.id}
              title={t.name}
              subtitle={!t.model && t.files.every((f) => /\.pdf$/i.test(f)) ? "One image per page" : t.note}
              keywords={[t.id, ...({ jpg: ["jpeg"], step: ["stp", "cad", "cnc"], iges: ["igs", "cad", "cnc"], stl: ["3d", "print"], "3mf": ["3d", "print"] }[t.id] ?? [])]}
              icon={tinted(t.id === "pdf" ? Icon.Document : t.model ? Icon.Box : Icon.Image)}
              accessories={t.files.length < files.length ? [{ text: `${t.files.length} of ${files.length} files` }] : []}
              actions={
                <ActionPanel>
                  <Action title={`Convert to ${t.name}`} icon={Icon.ArrowRight} onAction={() => hand({ files: t.files, to: t.id })} />
                  {t.files.some((f) => images.includes(f)) && t.id !== "pdf" && (
                    <Action.Push title={`Convert to ${t.name} and Resize`} icon={Icon.ArrowsContract} target={<Sizes files={t.files.filter((f) => images.includes(f))} to={t.id} />} />
                  )}
                </ActionPanel>
              }
            />
          ))}
          {images.length > 1 && (
            <List.Item
              title="One PDF"
              subtitle={`All ${images.length} images, one per page, in name order`}
              keywords={["combine", "merge", "pdf"]}
              icon={tinted(Icon.PlusTopRightSquare)}
              actions={
                <ActionPanel>
                  <Action title="Combine into One PDF" icon={Icon.ArrowRight} onAction={() => hand({ files: images, to: "combined" })} />
                </ActionPanel>
              }
            />
          )}
          {images.length > 0 && (
            <List.Item
              title="Resize…"
              subtitle="Same type, by percentage, pixels or file size"
              keywords={["compress", "smaller", "size"]}
              icon={tinted(Icon.ArrowsContract)}
              actions={
                <ActionPanel>
                  <Action.Push title="Choose a Size" icon={Icon.ArrowRight} target={<Sizes files={images} />} />
                </ActionPanel>
              }
            />
          )}
        </List.Section>
      )}
    </List>
  );
}
