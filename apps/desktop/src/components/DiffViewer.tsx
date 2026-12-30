export function DiffViewer({ diff }: { diff: string }) {
  if (!diff.trim()) {
    return <div className="empty-state">Select a changed file to inspect its unified diff.</div>;
  }

  return (
    <div className="diff-viewer" role="region" aria-label="Unified diff viewer">
      {diff.split(/\r?\n/).map((line, i) => {
        let cls = "diff-line";
        if (line.startsWith("+") && !line.startsWith("+++")) cls += " add";
        else if (line.startsWith("-") && !line.startsWith("---")) cls += " del";
        else if (line.startsWith("@@")) cls += " hunk";
        else if (line.startsWith("diff ") || line.startsWith("index ") || line.startsWith("---") || line.startsWith("+++")) cls += " meta";
        return (
          <div key={i} className={cls}>
            <span className="diff-ln">{i + 1}</span>
            <span className="diff-code">{line || " "}</span>
          </div>
        );
      })}
    </div>
  );
}
