import { Children, isValidElement, useId, useRef, useState, type ReactNode } from 'react'
import Select from 'react-select'
import { Check, ChevronDown } from '@untitledui/icons'
import { Icon, type IconName } from './ui'

type ChoiceProps = {
  name?: string, required?: boolean, disabled?: boolean, autoFocus?: boolean,
  value?: string, defaultValue?: string | number, onChange?: (value: string) => void,
  className?: string, 'aria-label'?: string, icon?: IconName, children: ReactNode,
}

type Item = { value: string, label: string, isDisabled: boolean }

// Preserve the existing option labels, IDs and form names, including optional empty values.
export function Choice({ children, disabled, required, autoFocus, value, defaultValue, name,
  onChange, className = '', icon, 'aria-label': label }: ChoiceProps) {
  const host = useRef<HTMLDivElement>(null)
  const [portal, setPortal] = useState<HTMLElement | null>(null)
  const [local, setLocal] = useState(defaultValue)
  const id = useId()
  const items = Children.toArray(children).flatMap(child => {
    if (!isValidElement<{ value: string | number, disabled?: boolean, children: ReactNode }>(child)) return []
    return [{ value: String(child.props.value), label: Children.toArray(child.props.children).join(''), isDisabled: !!child.props.disabled }]
  })
  const placeholder = items.find(o => o.isDisabled && !o.value)
  const options = items.filter(o => o !== placeholder)
  const selected = String(value ?? local ?? items[0]?.value ?? '')
  return <div ref={host} className={'choice ' + className}>
    {icon && <Icon name={icon} size={18} />}
    <Select<Item, false> unstyled classNamePrefix="hc-select" instanceId={id} aria-label={label}
      options={options} name={name} required={required} autoFocus={autoFocus} isDisabled={disabled}
      value={options.find(o => o.value === selected) ?? null} placeholder={placeholder?.label ?? 'Selecionar'}
      onChange={option => {
        if (option) { setLocal(option.value); onChange?.(option.value) }
      }}
      isSearchable={!!icon || options.length > 5}
      noOptionsMessage={() => 'Nenhum resultado encontrado'}
      screenReaderStatus={({ count }) => count + (count === 1 ? ' opção' : ' opções')}
      components={{ IndicatorSeparator: null, DropdownIndicator: () => <ChevronDown width={17} height={17} /> }}
      formatOptionLabel={(o, meta) => meta.context === 'value' ? o.label : <span className="choice-row">
        {o.label}{o.value === selected && <Check width={18} height={18} />}
      </span>}
      onMenuOpen={() => setPortal(host.current?.closest('dialog') ?? document.body)}
      menuPortalTarget={portal} menuPosition="fixed" menuPlacement="auto" maxMenuHeight={245} minMenuHeight={90}
      menuShouldScrollIntoView={false} tabSelectsValue={false}
      styles={{ menuPortal: base => ({ ...base, zIndex: 2000 }) }}
    />
  </div>
}
