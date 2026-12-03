import './usageEditorial.css';

export interface UsageTotalItem {
  readonly id: string;
  readonly label: string;
  readonly value: string;
  readonly title?: string;
  readonly sub?: string;
}

export function UsageTotalsStrip({
  title,
  aside,
  items,
}: {
  readonly title?: string;
  readonly aside?: string;
  readonly items: readonly UsageTotalItem[];
}) {
  return (
    <section className="usage-editorial-section">
      {title ? (
        <div className="usage-editorial-section__head">
          <h3 className="usage-editorial-section__title">{title}</h3>
          {aside ? <span className="usage-editorial-section__aside">{aside}</span> : null}
        </div>
      ) : null}
      <dl className="usage-editorial-totals">
        {items.map((item) => (
          <div key={item.id} className="usage-editorial-totals__item">
            <dt className="usage-editorial-totals__label" title={item.label}>
              {item.label}
            </dt>
            <dd className="usage-editorial-totals__value" title={item.title ?? item.value}>
              {item.value}
            </dd>
            {item.sub ? <span className="usage-editorial-totals__sub">{item.sub}</span> : null}
          </div>
        ))}
      </dl>
    </section>
  );
}
