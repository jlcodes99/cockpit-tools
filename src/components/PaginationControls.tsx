import { ChevronLeft, ChevronRight, Rows3 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { SingleSelectFilterDropdown } from './SingleSelectFilterDropdown';

interface PaginationControlsProps {
  totalItems: number;
  currentPage: number;
  totalPages: number;
  pageSize: number;
  pageSizeOptions: readonly number[];
  rangeStart: number;
  rangeEnd: number;
  canGoPrevious: boolean;
  canGoNext: boolean;
  onPageSizeChange: (pageSize: number) => void;
  onPreviousPage: () => void;
  onNextPage: () => void;
}

export function PaginationControls({
  totalItems,
  currentPage,
  totalPages,
  pageSize,
  pageSizeOptions,
  rangeStart,
  rangeEnd,
  canGoPrevious,
  canGoNext,
  onPageSizeChange,
  onPreviousPage,
  onNextPage,
}: PaginationControlsProps) {
  const { t } = useTranslation();

  if (totalItems === 0) {
    return null;
  }

  const rangeLabel = t('pagination.info', {
    start: rangeStart,
    end: rangeEnd,
    total: totalItems,
    defaultValue: 'Showing {{start}} - {{end}} of {{total}}',
  });
  const previousLabel = t('pagination.prev', 'Previous');
  const nextLabel = t('pagination.next', 'Next');

  return (
    <div className="pagination-container">
      <div className="pagination-info" title={rangeLabel}>{rangeLabel}</div>
      <div className="pagination-controls">
        <SingleSelectFilterDropdown
          value={String(pageSize)}
          options={pageSizeOptions.map((count) => ({
            value: String(count),
            label: t('pagination.perPage', {
              count,
              defaultValue: '{{count}} / page',
            }),
          }))}
          ariaLabel={t('pagination.perPage', {
            count: pageSize,
            defaultValue: '{{count}} / page',
          })}
          icon={<Rows3 size={14} />}
          onChange={(value) => onPageSizeChange(Number.parseInt(value, 10))}
        />
        <div className="pagination-buttons">
          <button
            type="button"
            className="pagination-btn"
            aria-label={previousLabel}
            title={previousLabel}
            onClick={onPreviousPage}
            disabled={!canGoPrevious}
          >
            <ChevronLeft size={16} aria-hidden="true" />
            <span>{previousLabel}</span>
          </button>
          <span className="pagination-page">
            {t('pagination.page', {
              current: currentPage,
              total: totalPages,
              defaultValue: 'Page {{current}} / {{total}}',
            })}
          </span>
          <button
            type="button"
            className="pagination-btn"
            aria-label={nextLabel}
            title={nextLabel}
            onClick={onNextPage}
            disabled={!canGoNext}
          >
            <ChevronRight size={16} aria-hidden="true" />
            <span>{nextLabel}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
