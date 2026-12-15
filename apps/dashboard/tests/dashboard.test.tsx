import { describe, it, expect } from 'vitest';
import { render, screen } from '@testing-library/react';
import '@testing-library/jest-dom';
import { DiffViewer } from '../src/components/DiffViewer';
import { JsonEditor } from '../src/components/JsonEditor';

describe('Dashboard Reusable Components', () => {
  it('renders DiffViewer entries for ADDED, MODIFIED, and REMOVED', () => {
    render(
      <DiffViewer
        entries={[
          { key: 'is_auto_restart', kind: 'MODIFIED', old_value: false, new_value: true },
          { key: 'new_flag', kind: 'ADDED', new_value: 'enabled' },
          { key: 'old_flag', kind: 'REMOVED', old_value: 123 },
        ]}
      />
    );

    expect(screen.getByText('is_auto_restart')).toBeInTheDocument();
    expect(screen.getByText('MODIFIED')).toBeInTheDocument();
    expect(screen.getByText('ADDED')).toBeInTheDocument();
    expect(screen.getByText('REMOVED')).toBeInTheDocument();
  });

  it('renders JsonEditor with formatted JSON', () => {
    render(<JsonEditor value={{ versionCode: 6 }} />);
    const textarea = screen.getByRole('textbox') as HTMLTextAreaElement;
    expect(textarea.value).toContain('"versionCode": 6');
  });
});

