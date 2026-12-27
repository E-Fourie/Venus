import { Action, ActionPanel, Icon, List } from "@raycast/api";
import { usePromise } from "@raycast/utils";
import { called, hand, Job, only, selection, tinted } from "./lib";
import { Problem } from "./problem";
import { Sizes } from "./resize";

const CHANGES: [Job["tool"] & string, string, string][] = [
  ["revcomp", "Reverse Complement", "The other strand, as FASTA"],
  ["rna", "To RNA", "T becomes U"],
  ["dna", "To DNA", "U becomes T"],
  ["protein", "To Protein", "Each marked gene, or the whole sequence"],
];

export default function Convert() {
  const { data, isLoading, error, revalidate } = usePromise(selection, [], { onError: () => {} });
  const files = data?.files ?? [], images = only(data, "image"), dna = only(data, "dna"), pages = files.filter((f) => f.kind === "image" || f.kind === "pdf").map((f) => f.path), what = called(files.map((f) => f.path));
  return (
    <List isLoading={isLoading} searchBarPlaceholder={data ? `Convert ${what} to…` : "Convert to…"}>
      {error ? (
        <Problem title="Nothing to convert" error={error} retry={revalidate} />
      ) : data?.mixed ? (
        <Problem title="Select files of the same type" error={new Error(data.mixed)} retry={revalidate}>
          {data.together && <Action title="Combine into One PDF Instead" icon={Icon.PlusTopRightSquare} onAction={() => hand({ files: pages, to: "combined" })} />}
        </Problem>
      ) : (
        <List.Section title={files.length ? what : ""} subtitle="Saved next to the original">
          {data?.types.map((t) => (
            <List.Item
              key={t.id}
              title={t.name}
              subtitle={!t.model && !t.dna && t.files.every((f) => /\.pdf$/i.test(f)) ? "One image per page" : t.note}
              keywords={[t.id, ...({ jpg: ["jpeg"], step: ["stp", "cad", "cnc"], iges: ["igs", "cad", "cnc"], fa: ["fasta", "dna", "rna", "sequence"], gb: ["gbk", "dna"], gff: ["features", "dna"], stl: ["3d", "print"], "3mf": ["3d", "print"] }[t.id] ?? [])]}
              icon={tinted(t.id === "pdf" ? Icon.Document : t.model ? Icon.Box : t.dna ? Icon.Paragraph : Icon.Image)}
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
          {pages.length > 1 && (
            <List.Item
              title="One PDF"
              subtitle={`All ${pages.length}, in name order`}
              keywords={["combine", "merge", "pdf"]}
              icon={tinted(Icon.PlusTopRightSquare)}
              actions={
                <ActionPanel>
                  <Action title="Combine into One PDF" icon={Icon.ArrowRight} onAction={() => hand({ files: pages, to: "combined" })} />
                </ActionPanel>
              }
            />
          )}
          {dna.length > 0 &&
            CHANGES.map(([tool, title, note]) => (
              <List.Item
                key={tool}
                title={title}
                subtitle={note}
                keywords={["dna", "rna", "sequence", "translate", "strand"]}
                icon={tinted(Icon.Switch)}
                actions={
                  <ActionPanel>
                    <Action title={title} icon={Icon.ArrowRight} onAction={() => hand({ files: dna, tool })} />
                  </ActionPanel>
                }
              />
            ))}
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
