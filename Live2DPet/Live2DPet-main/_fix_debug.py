import re

with open(r'D:\Live2DPet-main\desktop-pet.html', 'r', encoding='utf-8') as f:
    content = f.read()

# Replace forceChat() call with showPetChat()
content = content.replace('window.electronAPI?.forceChat?.()', "window.electronAPI?.showPetChat?.('Test bubble!', 8000)")

# Replace forceChat label in the result display
content = content.replace("dbg.querySelector('pre').textContent += '\\n→ forceChat: ' + JSON.stringify(r);",
                          "dbg.querySelector('pre').textContent += '\\nshowPetChat: ' + JSON.stringify(r);")

with open(r'D:\Live2DPet-main\desktop-pet.html', 'w', encoding='utf-8') as f:
    f.write(content)

print('Done! Changes applied.')
