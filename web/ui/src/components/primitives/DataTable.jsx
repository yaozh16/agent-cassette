export default function DataTable({ children, className = '' }) {
  return (
    <div className="data-table-wrap" tabIndex="0" role="region" aria-label="可横向滚动的数据表格">
      <table className={`data-table ${className}`.trim()}>{children}</table>
    </div>
  );
}

export function EmptyRow({ colSpan, children = '暂无数据' }) {
  return (
    <tr>
      <td className="data-table__empty" colSpan={colSpan}>{children}</td>
    </tr>
  );
}
