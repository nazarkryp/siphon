import { Button } from "../../components/Button";
import { IconButton } from "../../components/IconButton";
import { TextField } from "../../components/TextField";
import { CloseIcon } from "../../components/icons";

/** Takes the site name from a link or a name: "https://www.Dood.to/d/x" gives "dood.to". */
export function siteName(input: string): string | null {
  const text = input.trim();
  if (!text) return null;
  let host: string;
  try {
    host = new URL(/^[a-z][a-z0-9+.-]*:\/\//i.test(text) ? text : `https://${text}`).hostname;
  } catch {
    return null;
  }
  host = host.toLowerCase().replace(/^www\./, "");
  return /^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(host) ? host : null;
}

/** Adds the site in `input` to `sites`. A site that is already in the list changes nothing. */
export function addSite(input: string, sites: string[]): { sites: string[] } | { error: string } {
  const site = siteName(input);
  if (!site) return { error: "Enter a site name like example.com, or a link to the site." };
  return { sites: sites.includes(site) ? sites : [...sites, site] };
}

interface PrefetchSitesProps {
  sites: string[];
  input: string;
  error: string | null;
  disabled: boolean;
  onInputChange: (input: string) => void;
  onAdd: () => void;
  onRemove: (site: string) => void;
}

export function PrefetchSites({
  sites,
  input,
  error,
  disabled,
  onInputChange,
  onAdd,
  onRemove,
}: PrefetchSitesProps) {
  return (
    <div className="settings__item settings__item--stacked settings__item--last">
      <TextField
        label={<span className="settings__label">More sites to prefetch</span>}
        hint={
          disabled
            ? "Turn on Smart prefetch to use this list."
            : "Siphon also asks about and prefetches links on these sites and their subdomains. It skips the home page. Add only sites whose links you can open more than once."
        }
        error={error}
        value={input}
        placeholder="example.com"
        disabled={disabled}
        onChange={(event) => onInputChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            onAdd();
          }
        }}
        trailing={
          <Button disabled={disabled || input.trim() === ""} onClick={onAdd}>
            Add
          </Button>
        }
      />
      {sites.length > 0 && (
        <ul className="settings__sites" aria-label="Sites to prefetch">
          {sites.map((site) => (
            <li key={site} className="settings__site">
              <span className="settings__site-name selectable">{site}</span>
              <IconButton
                size="sm"
                label={`Remove ${site}`}
                icon={<CloseIcon size="sm" />}
                disabled={disabled}
                onClick={() => onRemove(site)}
              />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
