import {
  Content,
  Item,
  Portal,
  Root,
  Trigger,
} from '@radix-ui/react-dropdown-menu';

type Props = {
  items: string[];
  label: string;
  onSelect: (item: string) => void;
};

export function Menu({ items, label, onSelect }: Props) {
  return (
    <Root modal={false}>
      <Trigger className='button button-plain group'>
        {label}
        <svg
          aria-hidden='true'
          className='text-haze size-3 transition-transform group-data-[state=open]:rotate-180'
          fill='none'
          stroke='currentColor'
          strokeLinecap='round'
          strokeLinejoin='round'
          strokeWidth='1.75'
          viewBox='0 0 12 12'
        >
          <path d='M2.5 4.5 6 8l3.5-3.5' />
        </svg>
      </Trigger>
      <Portal>
        <Content
          align='start'
          className='bg-raised border-line text-cream z-50 max-h-[min(360px,var(--radix-dropdown-menu-content-available-height))] min-w-[max(180px,var(--radix-dropdown-menu-trigger-width))] overflow-y-auto rounded-[10px] border p-1.5 shadow-[0_12px_32px_#00000066]'
          collisionPadding={12}
          sideOffset={6}
        >
          {items.map((item) => (
            <Item
              key={item}
              className='data-[highlighted]:bg-line flex min-h-10 cursor-pointer items-center rounded-[6px] px-3 text-[15px] outline-none select-none'
              onSelect={() => onSelect(item)}
            >
              {item}
            </Item>
          ))}
        </Content>
      </Portal>
    </Root>
  );
}
