import { useEffect, useId, useRef, useState } from 'react';
import type { KeyboardEvent, MouseEvent } from 'react';

export interface Choice {
  value: string;
  label: string;
}

interface Props {
  label: string;
  value: string;
  choices: Choice[];
  onChange: (value: string) => void;
  className?: string;
  /** Lets any text be typed; the choices become suggestions. */
  typed?: boolean;
  placeholder?: string;
}

/** A labelled dropdown drawn by the app, since browsers don't let pages style their own. */
export default function Picker({ label, value, choices, onChange, className = '', typed = false, placeholder }: Props) {
  const id = useId();
  const field = useRef<HTMLElement | null>(null);
  const list = useRef<HTMLUListElement>(null);
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState('');
  const [active, setActive] = useState(-1);
  const search = useRef({ text: '', at: 0 });

  const needle = filter.trim().toLowerCase();
  const shown = needle ? choices.filter((c) => c.label.toLowerCase().includes(needle)) : choices;
  const expanded = open && shown.length > 0;

  useEffect(() => {
    if (expanded) list.current?.scrollIntoView({ block: 'nearest' });
  }, [expanded]);
  useEffect(() => {
    if (expanded) list.current?.children[active]?.scrollIntoView({ block: 'nearest' });
  }, [expanded, active]);

  const show = (): void => {
    setFilter('');
    setActive(choices.findIndex((c) => c.value === value));
    setOpen(true);
  };
  const choose = (choice: Choice | undefined): void => {
    if (choice) onChange(choice.value);
    setOpen(false);
  };

  const onKeyDown = (e: KeyboardEvent): void => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!expanded) show();
      else if (e.key === 'ArrowDown') setActive((active + 1) % shown.length);
      else setActive(active <= 0 ? shown.length - 1 : active - 1);
    } else if (e.key === 'Escape' && expanded) {
      e.preventDefault();
      setOpen(false);
    } else if (typed) {
      if (e.key === 'Enter' && expanded && shown[active]) {
        e.preventDefault();
        choose(shown[active]);
      }
    } else if (expanded && (e.key === 'Home' || e.key === 'End')) {
      e.preventDefault();
      setActive(e.key === 'Home' ? 0 : shown.length - 1);
    } else if (e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.metaKey && !e.altKey) {
      // Typing jumps to a choice, as in a native dropdown.
      const recent = e.timeStamp - search.current.at < 700;
      search.current = { text: (recent ? search.current.text : '') + e.key.toLowerCase(), at: e.timeStamp };
      const found = choices.findIndex((c) => c.label.toLowerCase().startsWith(search.current.text));
      if (found < 0) return;
      if (!expanded) show();
      setActive(found);
    }
  };
  /** Enter and Space also arrive here, as clicks without a pointer. */
  const onButtonClick = (e: MouseEvent): void => {
    if (!expanded) show();
    else if (e.detail === 0) choose(shown[active]);
    else setOpen(false);
  };

  const shared = {
    role: 'combobox',
    'aria-labelledby': typed ? `${id}-label` : `${id}-label ${id}-value`,
    'aria-expanded': expanded,
    'aria-controls': `${id}-list`,
    'aria-activedescendant': expanded && shown[active] ? `${id}-${active}` : undefined,
    onKeyDown,
    onBlur: () => setOpen(false),
  };
  return (
    <div className={`dropdown-field ${className}`}>
      <span id={`${id}-label`} onClick={() => field.current?.focus()}>{label}</span>
      <div className="dropdown">
        {typed ? (
          <input
            {...shared}
            ref={(el) => { field.current = el; }}
            className={choices.length ? 'dropdown-control' : undefined}
            aria-autocomplete="list"
            autoComplete="off"
            spellCheck={false}
            value={value}
            placeholder={placeholder}
            onClick={() => { if (!expanded) show(); }}
            onChange={(e) => {
              onChange(e.target.value);
              setFilter(e.target.value);
              setActive(-1);
              setOpen(true);
            }}
          />
        ) : (
          <button {...shared} ref={(el) => { field.current = el; }} className="dropdown-control" type="button" aria-haspopup="listbox" onClick={onButtonClick}>
            <span id={`${id}-value`}>{choices.find((c) => c.value === value)?.label ?? placeholder}</span>
          </button>
        )}
        {expanded && (
          // Keeps focus on the field, so pressing an option or the scrollbar doesn't close the list.
          <ul ref={list} id={`${id}-list`} role="listbox" aria-labelledby={`${id}-label`} onMouseDown={(e) => e.preventDefault()}>
            {shown.map((c, i) => (
              <li
                key={c.value}
                id={`${id}-${i}`}
                role="option"
                aria-selected={c.value === value}
                className={i === active ? 'active' : undefined}
                onMouseMove={() => setActive(i)}
                onClick={() => choose(c)}
              >
                {c.label}
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
