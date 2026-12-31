// 匹配值直接展示，匹配语义通过就地帮助查看。
import Help from '../forms/Help';
import { matchTypeInfo, matchValueText } from './entryIdentity';

const explanationOf = (matchKey) => {
  switch (matchKey?.type) {
    case 'prefix':
      return '当请求中的对话内容以此记录值开头时，命中该响应映射。';
    case 'exact':
      return '只有请求中的对话内容与此记录值完全一致时，才会命中该响应映射。';
    case 'structured':
      return '请求需要满足下列结构字段；该条件通常用于没有可用对话文本的录制。';
    default:
      return '当前匹配类型无法识别，请检查条目原始数据。';
  }
};

export default function MatchConditionPanel({ matchKey }) {
  const type = matchTypeInfo(matchKey);
  return (
    <section className="mapping-section" aria-labelledby="match-condition-title">
      <div className="mapping-section__header">
        <div>
          <div className="mapping-section__eyebrow">请求</div>
          <h4 id="match-condition-title">匹配条件</h4>
        </div>
        <span className="form-field__heading"><span className={`match-type-label match-type-label--${type.tone}`}>{type.label}</span><Help label="匹配条件">{explanationOf(matchKey)}</Help></span>
      </div>
      <pre className="match-condition-value">{matchValueText(matchKey)}</pre>
    </section>
  );
}
