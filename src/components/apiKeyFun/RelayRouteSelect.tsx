import { useTranslation } from 'react-i18next';
import { Globe, Zap } from 'lucide-react';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { APIKEY_FUN_DIRECT_ENDPOINT, APIKEY_FUN_GLOBAL_ENDPOINT, relayRoute } from '../../utils/apikeyFunLinks';
import { useRemoteConfigStore } from '../../stores/useRemoteConfigStore';
import './RelayRouteSelect.css';

interface Props {
  value: string;
  onChange: (url: string) => void;
  disabled?: boolean;
  partner?: boolean;
  root?: boolean;
}

export function RelayRouteSelect({ value, onChange, disabled, partner, root }: Props) {
  const { t } = useTranslation();
  useRemoteConfigStore(state => state.state.relayRoutes?.revision);
  const selected = relayRoute(value);
  if (!partner && !selected) return null;
  const suffix = root || (selected && new URL(value).pathname === '/') ? '' : '/v1';
  const options = (['global', 'mainland'] as const).map(route => {
    const mainland = route === 'mainland';
    const url = (mainland ? APIKEY_FUN_DIRECT_ENDPOINT : APIKEY_FUN_GLOBAL_ENDPOINT) + suffix;
    const label = mainland ? t('apiKeyFun.route.mainland') : t('apiKeyFun.route.global');
    const detail = mainland ? t('apiKeyFun.route.limit') : '';
    return {
      value: route, label, title: [label, url, detail].filter(Boolean).join(' · '),
      leadingIcon: mainland ? <Zap size={14} /> : <Globe size={14} />,
      badge: <span className="ak-route-detail"><span title={url}>{url}</span>{detail && <small>{detail}</small>}</span>,
      url,
    };
  });
  return (
    <SingleSelectDropdown
      className="ak-route-selector" menuClassName="ak-route-menu"
      variant="compact" menuWidth={310} disabled={disabled}
      value={selected ?? ''} options={options}
      ariaLabel={t('apiKeyFun.route.label')} placeholder={t('apiKeyFun.route.custom')}
      onChange={route => {
        const choice = options.find(item => item.value === route);
        if (choice) onChange(choice.url);
      }}
    />
  );
}
