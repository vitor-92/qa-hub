import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";

/**
 * Renders model-written Markdown. Raw HTML in the source is dropped
 * (`skipHtml`), links get `rel="noopener noreferrer"`, and nothing is passed
 * to `dangerouslySetInnerHTML`: the output is React elements built by
 * react-markdown, which also strips `javascript:` URLs.
 */
export function Markdown({ source }: { source: string }) {
  return (
    <div className="qa-markdown">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        skipHtml
        components={{
          a: ({ href, children }) => (
            <a href={href} target="_blank" rel="noopener noreferrer nofollow">
              {children}
            </a>
          ),
          img: ({ alt }) => <span>{alt}</span>,
        }}
      >
        {source}
      </ReactMarkdown>
    </div>
  );
}
