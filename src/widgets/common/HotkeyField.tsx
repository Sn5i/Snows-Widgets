/** Turn a KeyboardEvent.code into the key name the global-shortcut plugin expects. */
function keyName(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^F\d{1,2}$/.test(code)) return code;
  return null;
}

/**
 * Click, then press a shortcut (at least one modifier + a letter, digit or F-key).
 * Backspace or Delete clears it.
 */
export default function HotkeyField({
  value,
  onChange,
  placeholder = "Click here, then press e.g. Ctrl+Alt+1",
  label,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  label?: string;
}) {
  return (
    <input
      readOnly
      aria-label={label}
      value={value}
      placeholder={placeholder}
      onKeyDown={(e) => {
        if (e.key === "Tab") return;
        e.preventDefault();
        if (e.key === "Backspace" || e.key === "Delete") return onChange("");
        const modifiers: string[] = [];
        if (e.ctrlKey) modifiers.push("Ctrl");
        if (e.altKey) modifiers.push("Alt");
        if (e.shiftKey) modifiers.push("Shift");
        if (e.metaKey) modifiers.push("Super");
        const key = keyName(e.code);
        if (!key || modifiers.length === 0) return;
        onChange([...modifiers, key].join("+"));
      }}
      className="snow-hotkey w-56 cursor-pointer bg-zinc-800 px-3 py-1.5 text-sm outline-none"
    />
  );
}
